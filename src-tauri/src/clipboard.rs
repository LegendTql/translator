//! "Translate copied text": the clipboard listener, the toggle shortcut and its notification.
//! Clipboard text is never logged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcut, GlobalShortcutExt, Shortcut};
use tauri_plugin_notification::NotificationExt;

use crate::commands::AppState;

#[derive(Clone, Serialize)]
struct WatchEvent {
    on: bool,
}

/// The toggle shortcut, trimmed; `Ok(None)` when empty (no shortcut).
pub fn parse_shortcut(s: &str) -> Result<Option<Shortcut>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<Shortcut>().map(Some).map_err(|_| format!("\"{s}\" isn't a valid shortcut"))
}

fn registration_error(s: &str) -> String {
    format!("Can't use {}: another app may already use it", s.trim())
}

/// The global-shortcut calls the shortcut swap needs; tests use a fake.
pub(crate) trait Hotkeys {
    fn is_registered(&self, key: Shortcut) -> bool;
    fn register(&self, key: Shortcut) -> Result<(), String>;
    fn unregister(&self, key: Shortcut) -> Result<(), String>;
}

impl<R: Runtime> Hotkeys for GlobalShortcut<R> {
    fn is_registered(&self, key: Shortcut) -> bool {
        GlobalShortcut::is_registered(self, key)
    }
    fn register(&self, key: Shortcut) -> Result<(), String> {
        GlobalShortcut::register(self, key).map_err(|e| e.to_string())
    }
    fn unregister(&self, key: Shortcut) -> Result<(), String> {
        GlobalShortcut::unregister(self, key).map_err(|e| e.to_string())
    }
}

/// Moves the toggle shortcut from `old` to `new` (`new_text` as typed, for the message). If `new`
/// cannot be registered, `old` is registered again (when it was) and the registration message is
/// returned.
pub(crate) fn swap_shortcut(
    keys: &dyn Hotkeys,
    old: Option<Shortcut>,
    new: Option<Shortcut>,
    new_text: &str,
) -> Result<(), String> {
    let old = old.filter(|&k| keys.is_registered(k));
    if let Some(k) = old {
        if let Err(e) = keys.unregister(k) {
            eprintln!("failed to unregister the clipboard shortcut: {e}");
        }
    }
    let Some(k) = new else { return Ok(()) };
    if keys.register(k).is_err() {
        if let Some(o) = old {
            if let Err(e) = keys.register(o) {
                eprintln!("failed to restore the clipboard shortcut: {e}");
            }
        }
        return Err(registration_error(new_text));
    }
    Ok(())
}

/// Registers the saved shortcut at startup. A failure is returned for Settings to show; it never
/// stops the app.
fn register_saved(keys: &dyn Hotkeys, shortcut: &str) -> Option<String> {
    match parse_shortcut(shortcut) {
        Ok(Some(k)) => keys.register(k).err().map(|_| registration_error(shortcut)),
        Ok(None) => None,
        Err(e) => Some(e),
    }
}

/// Saves "Translate copied text" as `on`, then switches the watcher. If the save fails nothing
/// changes.
pub(crate) fn set_watch(state: &AppState, on: bool) -> Result<(), String> {
    let mut settings = state.settings.lock().unwrap();
    let mut next = settings.clone();
    next.clipboard_watch = on;
    translator_core::save_settings(&state.settings_path, &next).map_err(|e| e.to_string())?;
    *settings = next;
    state.watch.store(on, Ordering::SeqCst);
    Ok(())
}

pub(crate) fn emit_watch<R: Runtime>(app: &AppHandle<R>, on: bool) {
    if let Err(e) = app.emit("clipboard-watch", WatchEvent { on }) {
        eprintln!("failed to emit the clipboard setting: {e}");
    }
}

/// The toggle shortcut was pressed: flips the setting, tells the UI and shows a notification.
pub fn toggle_from_shortcut<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let on = !state.watch.load(Ordering::SeqCst);
    let body = match set_watch(&state, on) {
        Ok(()) => {
            emit_watch(app, on);
            if on { "Clipboard translation: on" } else { "Clipboard translation: off" }
        }
        Err(e) => {
            eprintln!("failed to save the clipboard setting: {e}");
            "Couldn't change clipboard translation: settings could not be saved"
        }
    };
    if let Err(e) = app.notification().builder().title("Translator").body(body).show() {
        eprintln!("failed to show the notification: {e}");
    }
}

/// Startup: registers the saved shortcut (a failure only sets `shortcut_error`) and starts the
/// watcher. `AppState` must be managed already.
pub fn init(app: &AppHandle) {
    let state = app.state::<AppState>();
    let shortcut = state.settings.lock().unwrap().clipboard_shortcut.clone();
    if let Some(e) = register_saved(app.global_shortcut(), &shortcut) {
        eprintln!("clipboard shortcut not registered: {e}");
        *state.shortcut_error.lock().unwrap() = Some(e);
    }
    spawn_watcher(app.clone(), state.watch.clone());
}

/// Listens for clipboard changes and emits `"clipboard-text"` for each copy worth translating
/// while `watch` is on. Does nothing off Windows.
#[cfg(not(windows))]
pub fn spawn_watcher(app: AppHandle, watch: Arc<AtomicBool>) {
    let _ = (app, watch);
}

/// Listens for clipboard changes on its own thread and emits `"clipboard-text"` for each copy
/// worth translating while `watch` is on.
#[cfg(windows)]
pub fn spawn_watcher(app: AppHandle, watch: Arc<AtomicBool>) {
    let spawned = std::thread::Builder::new()
        .name("clipboard-watcher".into())
        .spawn(move || watch_clipboard(app, watch));
    if let Err(e) = spawned {
        eprintln!("failed to start the clipboard watcher: {e}");
    }
}

/// Clipboard formats whose presence says a copy is private (password managers): skip it.
#[cfg(windows)]
const DO_NOT_MONITOR: [&str; 2] = ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"];

/// A DWORD format: 0 keeps the copy out of clipboard history (and out of translation); any other
/// value allows it.
#[cfg(windows)]
const HISTORY_FORMAT: &str = "CanIncludeInClipboardHistory";

/// `CanIncludeInClipboardHistory`'s data says "exclude": a DWORD equal to 0. Missing, unreadable or
/// short data excludes nothing.
#[cfg_attr(not(windows), allow(dead_code))]
fn excluded_from_history(value: Option<&[u8]>) -> bool {
    value.and_then(|b| b.get(..4)).is_some_and(|dword| dword == [0, 0, 0, 0])
}

#[cfg(windows)]
#[derive(Clone, Serialize)]
struct ClipboardText {
    text: String,
}

#[cfg(windows)]
fn watch_clipboard(app: AppHandle, watch: Arc<AtomicBool>) {
    use clipboard_win::{formats, raw, Clipboard, Monitor};

    let mut monitor = match Monitor::new() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("clipboard watcher failed to start: {e}");
            return;
        }
    };
    let skip_formats: Vec<u32> = DO_NOT_MONITOR
        .into_iter()
        .filter_map(raw::register_format)
        .map(|f| f.get())
        .collect();
    let history_format = raw::register_format(HISTORY_FORMAT).map(|f| f.get());
    loop {
        match monitor.recv() {
            Ok(true) => {}
            // A shutdown request; nothing sends one.
            Ok(false) => return,
            Err(e) => {
                eprintln!("clipboard watcher stopped: {e}");
                return;
            }
        }
        if !watch.load(Ordering::SeqCst) {
            continue;
        }
        // Read with the clipboard open, and close it (drop) before emitting. Any read failure skips
        // this copy only.
        let text = {
            let Ok(_open) = Clipboard::new_attempts(10) else { continue };
            if skip_formats.iter().any(|&f| raw::is_format_avail(f))
                || !raw::is_format_avail(formats::CF_UNICODETEXT)
            {
                continue;
            }
            if let Some(f) = history_format.filter(|&f| raw::is_format_avail(f)) {
                let mut data = Vec::new();
                let read = raw::get_vec(f, &mut data).is_ok();
                if excluded_from_history(read.then_some(data.as_slice())) {
                    continue;
                }
            }
            match clipboard_win::get::<String, _>(formats::Unicode) {
                Ok(text) => text,
                Err(_) => continue,
            }
        };
        let Some(text) = translator_core::clip_candidate(&text) else { continue };
        if app.emit("clipboard-text", ClipboardText { text }).is_err() {
            eprintln!("failed to emit copied text");
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::path::PathBuf;
    use translator_core::{load_settings, MemorySecrets};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("translator-clipboard-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn key(s: &str) -> Shortcut {
        parse_shortcut(s).unwrap().unwrap()
    }

    #[test]
    fn parses_shortcuts() {
        assert!(matches!(parse_shortcut("Ctrl+Alt+C"), Ok(Some(_))));
        assert_eq!(parse_shortcut(" Ctrl+Alt+C ").unwrap(), parse_shortcut("Ctrl+Alt+C").unwrap());
        assert!(matches!(parse_shortcut("  "), Ok(None)));
        assert!(matches!(parse_shortcut(""), Ok(None)));
        assert_eq!(parse_shortcut("Ctrl+Nope").unwrap_err(), "\"Ctrl+Nope\" isn't a valid shortcut");
    }

    #[test]
    fn only_a_zero_dword_excludes_from_history() {
        assert!(excluded_from_history(Some(&[0, 0, 0, 0])));
        assert!(!excluded_from_history(Some(&[1, 0, 0, 0])));
        assert!(!excluded_from_history(None));
        assert!(!excluded_from_history(Some(&[0, 0])));
        assert!(!excluded_from_history(Some(&[])));
        // GlobalSize may round the block up: only the first DWORD counts.
        assert!(excluded_from_history(Some(&[0, 0, 0, 0, 7, 7, 7, 7])));
    }

    #[test]
    fn set_watch_persists() {
        let dir = temp_dir("persist");
        let state = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        assert!(!state.watch.load(Ordering::SeqCst));
        set_watch(&state, true).unwrap();
        assert!(state.watch.load(Ordering::SeqCst));
        assert!(state.settings.lock().unwrap().clipboard_watch);
        assert!(load_settings(&dir.join("settings.json")).clipboard_watch);
        // A restart starts with it on.
        let again = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        assert!(again.watch.load(Ordering::SeqCst));
        set_watch(&state, false).unwrap();
        assert!(!state.watch.load(Ordering::SeqCst));
        assert!(!load_settings(&dir.join("settings.json")).clipboard_watch);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_watch_failure_keeps_flag() {
        let dir = temp_dir("unwritable");
        std::fs::create_dir_all(&dir).unwrap();
        let mut state = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        // The settings "file" is a directory: the save fails.
        state.settings_path = dir.clone();
        assert!(set_watch(&state, true).is_err());
        assert!(!state.watch.load(Ordering::SeqCst));
        assert!(!state.settings.lock().unwrap().clipboard_watch);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(dir.with_extension("tmp"));
    }

    /// Global shortcuts in memory; registering one in `taken` fails as if another app held it.
    #[derive(Default)]
    pub(crate) struct FakeKeys {
        pub registered: RefCell<HashSet<u32>>,
        pub taken: HashSet<u32>,
    }

    impl FakeKeys {
        pub fn holding(keys: &[&str]) -> Self {
            let fake = Self::default();
            for k in keys {
                fake.registered.borrow_mut().insert(key(k).id());
            }
            fake
        }
        pub fn taking(mut self, k: &str) -> Self {
            self.taken.insert(key(k).id());
            self
        }
        pub fn has(&self, k: &str) -> bool {
            self.registered.borrow().contains(&key(k).id())
        }
    }

    impl Hotkeys for FakeKeys {
        fn is_registered(&self, key: Shortcut) -> bool {
            self.registered.borrow().contains(&key.id())
        }
        fn register(&self, key: Shortcut) -> Result<(), String> {
            if self.taken.contains(&key.id()) || !self.registered.borrow_mut().insert(key.id()) {
                return Err("HotKey already registered".into());
            }
            Ok(())
        }
        fn unregister(&self, key: Shortcut) -> Result<(), String> {
            self.registered.borrow_mut().remove(&key.id());
            Ok(())
        }
    }

    #[test]
    fn swap_moves_the_shortcut() {
        let keys = FakeKeys::holding(&["Ctrl+Alt+C"]);
        swap_shortcut(&keys, Some(key("Ctrl+Alt+C")), Some(key("Ctrl+Shift+T")), "Ctrl+Shift+T").unwrap();
        assert!(!keys.has("Ctrl+Alt+C"));
        assert!(keys.has("Ctrl+Shift+T"));
        // Emptied: no shortcut at all.
        swap_shortcut(&keys, Some(key("Ctrl+Shift+T")), None, "").unwrap();
        assert!(keys.registered.borrow().is_empty());
    }

    #[test]
    fn swap_to_a_taken_shortcut_keeps_the_old_one() {
        let keys = FakeKeys::holding(&["Ctrl+Alt+C"]).taking("Ctrl+Shift+T");
        assert_eq!(
            swap_shortcut(&keys, Some(key("Ctrl+Alt+C")), Some(key("Ctrl+Shift+T")), " Ctrl+Shift+T ").unwrap_err(),
            "Can't use Ctrl+Shift+T: another app may already use it"
        );
        assert!(keys.has("Ctrl+Alt+C"));
        assert!(!keys.has("Ctrl+Shift+T"));
    }

    #[test]
    fn swap_does_not_register_an_old_shortcut_that_was_never_registered() {
        // Startup could not register Ctrl+Alt+C; a failing swap must not grab it now either.
        let keys = FakeKeys::default().taking("Ctrl+Shift+T");
        assert!(swap_shortcut(&keys, Some(key("Ctrl+Alt+C")), Some(key("Ctrl+Shift+T")), "Ctrl+Shift+T").is_err());
        assert!(keys.registered.borrow().is_empty());
    }

    #[test]
    fn startup_registration_failure_is_reported_not_fatal() {
        let keys = FakeKeys::default();
        assert_eq!(register_saved(&keys, "Ctrl+Alt+C"), None);
        assert!(keys.has("Ctrl+Alt+C"));

        let taken = FakeKeys::default().taking("Ctrl+Alt+C");
        assert_eq!(
            register_saved(&taken, "Ctrl+Alt+C").as_deref(),
            Some("Can't use Ctrl+Alt+C: another app may already use it")
        );
        assert_eq!(register_saved(&taken, "Ctrl+Nope").as_deref(), Some("\"Ctrl+Nope\" isn't a valid shortcut"));
        assert_eq!(register_saved(&taken, ""), None);
        assert!(taken.registered.borrow().is_empty());
    }
}
