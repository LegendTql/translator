use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::i18n::Msg;

/// Most unstarred entries kept; starred entries are never pruned.
pub const HISTORY_UNSTARRED_MAX: usize = 1000;

const CURRENT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub created_at: i64,
    pub source_text: String,
    pub output: String,
    pub source: String,
    pub target: String,
    pub engine: String,
    pub starred: bool,
    /// Translated from a picture; the text was read by OCR or an AI engine.
    #[serde(default)]
    pub from_picture: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct NewEntry {
    pub source_text: String,
    pub output: String,
    pub source: String,
    pub target: String,
    pub engine: String,
    #[serde(default)]
    pub from_picture: bool,
}

/// Messages never contain entry text. They are in the interface language (see [`crate::i18n`]).
#[derive(Clone, Debug, PartialEq)]
pub enum HistoryError {
    Empty,
    Io(String),
}

impl std::fmt::Display for HistoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HistoryError::Empty => f.write_str(Msg::HistoryEmpty.text()),
            HistoryError::Io(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for HistoryError {}

#[derive(Serialize, Deserialize)]
struct HistoryFile {
    version: u32,
    entries: Vec<HistoryEntry>,
}

/// Translation history, newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    entries: Vec<HistoryEntry>,
    /// False when the file on disk could not be read and could not be set aside: saving would destroy it.
    unsafe_to_write: bool,
}

impl History {
    /// Loads history; never fails. A missing file gives an empty history; an unreadable,
    /// invalid or newer-version file is copied to `<path>.bad` and an empty history is returned.
    pub fn load(path: &Path) -> History {
        let text = match std::fs::read(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return History::default(),
            Err(_) => {
                let kept = std::fs::copy(path, bad_path(path)).is_ok();
                return History { unsafe_to_write: !kept, ..History::default() };
            }
        };
        match serde_json::from_slice::<HistoryFile>(&text) {
            Ok(f) if f.version == CURRENT_VERSION => History { entries: f.entries, unsafe_to_write: false },
            _ => {
                let kept = std::fs::write(bad_path(path), &text).is_ok();
                History { unsafe_to_write: !kept, ..History::default() }
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), HistoryError> {
        if self.unsafe_to_write {
            return Err(HistoryError::Io(Msg::HistoryUnreadable.text().into()));
        }
        let io = |e: std::io::Error| HistoryError::Io(e.to_string());
        let file = HistoryFile { version: CURRENT_VERSION, entries: self.entries.clone() };
        let json = serde_json::to_string(&file).map_err(|e| HistoryError::Io(e.to_string()))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        std::fs::write(&tmp, json).map_err(io)?;
        std::fs::rename(&tmp, path).map_err(io)
    }

    pub fn entries(&self) -> &[HistoryEntry] {
        &self.entries
    }

    /// Adds an entry at the front. The same text and target replaces the old entry (keeping its
    /// id and star) and moves to the front. Unstarred entries beyond the limit are dropped.
    pub fn add(&mut self, e: NewEntry, now_ms: i64) -> Result<HistoryEntry, HistoryError> {
        if e.source_text.trim().is_empty() || e.output.is_empty() {
            return Err(HistoryError::Empty);
        }
        let existing = self
            .entries
            .iter()
            .position(|x| x.source_text == e.source_text && x.target == e.target)
            .map(|i| self.entries.remove(i));
        let (id, starred) = match existing {
            Some(old) => (old.id, old.starred),
            None => (self.free_id(now_ms), false),
        };
        let entry = HistoryEntry {
            id,
            created_at: now_ms,
            source_text: e.source_text,
            output: e.output,
            source: e.source,
            target: e.target,
            engine: e.engine,
            starred,
            from_picture: e.from_picture,
        };
        self.entries.insert(0, entry.clone());
        let mut unstarred = 0;
        self.entries.retain(|x| {
            if x.starred {
                return true;
            }
            unstarred += 1;
            unstarred <= HISTORY_UNSTARRED_MAX
        });
        Ok(entry)
    }

    /// `false` when there is no entry with that id.
    pub fn set_starred(&mut self, id: &str, starred: bool) -> bool {
        match self.entries.iter_mut().find(|x| x.id == id) {
            Some(x) => {
                x.starred = starred;
                true
            }
            None => false,
        }
    }

    /// `false` when there is no entry with that id.
    pub fn delete(&mut self, id: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|x| x.id != id);
        self.entries.len() != before
    }

    fn free_id(&self, now_ms: i64) -> String {
        let taken = |id: &str| self.entries.iter().any(|x| x.id == id);
        let base = now_ms.to_string();
        if !taken(&base) {
            return base;
        }
        (1..).map(|n| format!("{base}-{n}")).find(|id| !taken(id)).expect("unbounded range")
    }
}

fn bad_path(path: &Path) -> std::ffi::OsString {
    let mut bad = path.as_os_str().to_owned();
    bad.push(".bad");
    bad
}
