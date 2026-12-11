use translator_core::history::{History, HistoryError, NewEntry, HISTORY_UNSTARRED_MAX};

fn ne(text: &str, target: &str, out: &str) -> NewEntry {
    NewEntry { source_text: text.into(), output: out.into(), source: "en".into(), target: target.into(), engine: "google-free".into(), from_picture: false }
}

#[test]
fn missing_file_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    assert!(History::load(&dir.path().join("history.json")).entries().is_empty());
}

#[test]
fn add_puts_newest_first_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    let mut h = History::default();
    h.add(ne("A", "zh-Hans", "a"), 1000).unwrap();
    h.add(ne("B", "zh-Hans", "b"), 2000).unwrap();
    assert_eq!(h.entries()[0].source_text, "B");
    h.save(&path).unwrap();
    assert_eq!(History::load(&path), h);
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(v["version"], 1);
    assert!(!dir.path().join("history.json.tmp").exists());
}

#[test]
fn add_rejects_blank_source_or_empty_output() {
    let mut h = History::default();
    assert_eq!(h.add(ne("  ", "zh-Hans", "x"), 1).unwrap_err(), HistoryError::Empty);
    assert_eq!(h.add(ne("A", "zh-Hans", ""), 1).unwrap_err(), HistoryError::Empty);
    assert!(h.entries().is_empty());
}

#[test]
fn same_text_and_target_replaces_and_moves_to_front() {
    let mut h = History::default();
    let a = h.add(ne("A", "zh-Hans", "x"), 1000).unwrap();
    h.add(ne("B", "zh-Hans", "b"), 2000).unwrap();
    assert!(h.set_starred(&a.id, true));
    let mut again = ne("A", "zh-Hans", "y");
    again.engine = "claude".into();
    h.add(again, 3000).unwrap();
    assert_eq!(h.entries().len(), 2);
    let first = &h.entries()[0];
    assert_eq!(first.id, a.id);
    assert_eq!(first.output, "y");
    assert_eq!(first.engine, "claude");
    assert_eq!(first.created_at, 3000);
    assert!(first.starred);
}

#[test]
fn same_text_other_target_is_a_new_entry() {
    let mut h = History::default();
    h.add(ne("A", "zh-Hans", "x"), 1000).unwrap();
    h.add(ne("A", "en-US", "x"), 2000).unwrap();
    assert_eq!(h.entries().len(), 2);
}

#[test]
fn ids_are_unique_within_the_same_ms() {
    let mut h = History::default();
    let a = h.add(ne("A", "zh-Hans", "x"), 1000).unwrap();
    let b = h.add(ne("B", "zh-Hans", "x"), 1000).unwrap();
    assert_ne!(a.id, b.id);
}

#[test]
fn prunes_oldest_unstarred_beyond_max() {
    let mut h = History::default();
    let first = h.add(ne("first", "zh-Hans", "x"), 0).unwrap();
    h.set_starred(&first.id, true);
    for i in 1..=HISTORY_UNSTARRED_MAX + 5 {
        h.add(ne(&format!("t{i}"), "zh-Hans", "x"), i as i64).unwrap();
    }
    assert_eq!(h.entries().len(), HISTORY_UNSTARRED_MAX + 1);
    assert_eq!(h.entries().iter().filter(|e| !e.starred).count(), HISTORY_UNSTARRED_MAX);
    assert!(h.entries().iter().any(|e| e.id == first.id));
    for i in 1..=5 {
        assert!(!h.entries().iter().any(|e| e.source_text == format!("t{i}")), "t{i} should be pruned");
    }
    assert!(h.entries().iter().any(|e| e.source_text == "t6"));
}

#[test]
fn set_starred_and_delete() {
    let mut h = History::default();
    let a = h.add(ne("A", "zh-Hans", "x"), 1000).unwrap();
    assert!(h.set_starred(&a.id, true));
    assert!(h.entries()[0].starred);
    assert!(!h.set_starred("nope", true));
    assert!(!h.delete("nope"));
    assert!(h.delete(&a.id));
    assert!(h.entries().is_empty());
}

#[test]
fn corrupt_file_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    std::fs::write(&path, b"{not json").unwrap();
    let mut h = History::load(&path);
    assert!(h.entries().is_empty());
    assert_eq!(std::fs::read(dir.path().join("history.json.bad")).unwrap(), b"{not json");
    h.add(ne("A", "zh-Hans", "x"), 1).unwrap();
    h.save(&path).unwrap();
    assert_eq!(History::load(&path).entries().len(), 1);
}

#[test]
fn unknown_version_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    std::fs::write(&path, br#"{"version":2,"entries":[]}"#).unwrap();
    assert!(History::load(&path).entries().is_empty());
    assert!(dir.path().join("history.json.bad").exists());
}

#[test]
fn unreadable_history_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    // Reading a directory fails with something other than NotFound, and so does copying it aside.
    std::fs::create_dir(&path).unwrap();
    let mut h = History::load(&path);
    assert!(h.entries().is_empty());
    h.add(ne("A", "zh-Hans", "a"), 1000).unwrap();
    assert_eq!(
        h.save(&path),
        Err(HistoryError::Io("History couldn't be read, so it was not overwritten".into()))
    );
    assert!(path.is_dir());
    assert!(!dir.path().join("history.json.tmp").exists());
}

#[test]
fn invalid_history_that_cannot_be_set_aside_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    std::fs::write(&path, "not json").unwrap();
    std::fs::create_dir(dir.path().join("history.json.bad")).unwrap(); // the set-aside write fails
    let mut h = History::load(&path);
    h.add(ne("A", "zh-Hans", "a"), 1000).unwrap();
    assert!(matches!(h.save(&path), Err(HistoryError::Io(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
}

#[test]
fn old_history_json_entries_are_not_from_picture() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.json");
    std::fs::write(
        &path,
        br#"{"version":1,"entries":[{"id":"1","created_at":1,"source_text":"a","output":"b","source":"en","target":"zh-Hans","engine":"google-free","starred":false}]}"#,
    )
    .unwrap();
    let h = History::load(&path);
    assert_eq!(h.entries().len(), 1);
    assert!(!h.entries()[0].from_picture);
}

#[test]
fn add_keeps_from_picture() {
    let mut h = History::default();
    let first = h.add(ne("A", "zh-Hans", "x"), 1000).unwrap();
    assert!(!first.from_picture);
    let mut again = ne("A", "zh-Hans", "x");
    again.from_picture = true;
    let second = h.add(again, 2000).unwrap();
    assert!(second.from_picture);
    assert_eq!(h.entries().len(), 1);
    assert!(h.entries()[0].from_picture);
}
