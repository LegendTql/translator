//! "Translate copied text": the clipboard listener, the toggle shortcut and its notification.
//! Clipboard text is never logged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcut, GlobalShortcutExt, Shortcut};
use tauri_plugin_notification::NotificationExt;

use translator_core::i18n::Msg;

use crate::commands::AppState;

#[derive(Clone, Serialize)]
struct WatchEvent {
    on: bool,
}

/// Why the toggle shortcut can't be used. It is put into words when shown, so Settings shows it in
/// the interface language of the moment.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShortcutError {
    /// Not a shortcut (the text as typed, trimmed).
    Invalid(String),
    /// Could not be registered; another app may hold it.
    Taken(String),
}

impl std::fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            ShortcutError::Invalid(s) => Msg::ShortcutInvalid.fill(&[("shortcut", s)]),
            ShortcutError::Taken(s) => Msg::ShortcutTaken.fill(&[("shortcut", s)]),
        };
        f.write_str(&text)
    }
}

/// The toggle shortcut, trimmed; `Ok(None)` when empty (no shortcut).
pub(crate) fn parse_shortcut(s: &str) -> Result<Option<Shortcut>, ShortcutError> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.parse::<Shortcut>().map(Some).map_err(|_| ShortcutError::Invalid(s.to_string()))
}

fn registration_error(s: &str) -> ShortcutError {
    ShortcutError::Taken(s.trim().to_string())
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
) -> Result<(), ShortcutError> {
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
fn register_saved(keys: &dyn Hotkeys, shortcut: &str) -> Option<ShortcutError> {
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
            if on { Msg::ClipboardOn.text() } else { Msg::ClipboardOff.text() }
        }
        Err(e) => {
            eprintln!("failed to save the clipboard setting: {e}");
            Msg::ClipboardSaveFailed.text()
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
    spawn_watcher(app.clone(), state.watch.clone(), state.remote_copies.clone());
}

/// Listens for clipboard changes and emits `"clipboard-text"` for each copy worth translating
/// while `watch` is on. Does nothing off Windows.
#[cfg(not(windows))]
pub fn spawn_watcher(app: AppHandle, watch: Arc<AtomicBool>, remote_copies: Arc<AtomicBool>) {
    let _ = (app, watch, remote_copies);
}

/// Listens for clipboard changes on its own thread and emits `"clipboard-text"` for each copy
/// worth translating while `watch` is on; with `remote_copies` on, that includes copies Remote
/// Desktop brings over.
#[cfg(windows)]
pub fn spawn_watcher(app: AppHandle, watch: Arc<AtomicBool>, remote_copies: Arc<AtomicBool>) {
    let spawned = std::thread::Builder::new()
        .name("clipboard-watcher".into())
        .spawn(move || watch_clipboard(app, watch, remote_copies));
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

/// Processes that put text from a Remote Desktop connection on this clipboard: the Remote Desktop
/// clipboard service, the Remote Desktop Connection client, and the Remote Desktop / Windows App
/// client (WSL also uses it for Linux apps). Remote Desktop marks all of that text "not for
/// clipboard history".
#[cfg_attr(not(windows), allow(dead_code))]
const REMOTE_RELAYS: [&str; 3] = ["rdpclip.exe", "mstsc.exe", "msrdc.exe"];

#[cfg_attr(not(windows), allow(dead_code))]
fn is_remote_relay(exe: &str) -> bool {
    REMOTE_RELAYS.iter().any(|r| exe.eq_ignore_ascii_case(r))
}

/// The file name at the end of a Windows path.
#[cfg_attr(not(windows), allow(dead_code))]
fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

/// Whether a copy marked "not for clipboard history" is skipped. It is, unless remote copies are
/// on and a Remote Desktop process owns the clipboard. `owner` (the owner's file name) is only
/// called when remote copies are on.
#[cfg_attr(not(windows), allow(dead_code))]
fn history_mark_skips(remote_copies: bool, owner: impl FnOnce() -> Option<String>) -> bool {
    !(remote_copies && owner().is_some_and(|exe| is_remote_relay(&exe)))
}

/// Win32 calls the clipboard crate does not wrap.
#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardOwner() -> Handle;
        fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    /// File name of the process that owns the clipboard, e.g. `rdpclip.exe`. Call it with the
    /// clipboard open, so the owner cannot change meanwhile.
    pub fn clipboard_owner_exe() -> Option<String> {
        // SAFETY: Win32 calls with pointers to live locals; the buffer length passed is its size
        // and the returned length is within it; the process handle is closed before returning.
        unsafe {
            let window = GetClipboardOwner();
            if window.is_null() {
                return None;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(window, &mut pid);
            if pid == 0 {
                return None;
            }
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(process);
            let path = buf.get(..len as usize).filter(|_| ok)?;
            Some(super::exe_name(&String::from_utf16_lossy(path)))
        }
    }
}

#[cfg(windows)]
#[derive(Clone, Serialize)]
struct ClipboardText {
    text: String,
}

/// Most looks at one copy. A remote connection hands its text over on request, and another app
/// (e.g. a Remote Desktop client passing the copy on) may hold the clipboard meanwhile.
#[cfg(windows)]
const LOOKS: usize = 5;
/// Wait before looking again.
#[cfg(windows)]
const LOOK_AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(100);

#[cfg(windows)]
struct Formats {
    /// [`DO_NOT_MONITOR`], registered.
    skip: Vec<u32>,
    /// [`HISTORY_FORMAT`], registered.
    history: Option<u32>,
}

/// What one look at the clipboard found.
#[cfg(windows)]
enum Look {
    Text(String),
    /// Nothing to translate: no text, or a copy marked private.
    Skip,
    /// The clipboard was busy or its text could not be read.
    Busy,
}

/// Opens the clipboard, checks the copy and reads its text; the clipboard is closed (drop) on return.
#[cfg(windows)]
fn look(formats: &Formats, remote_copies: bool) -> Look {
    use clipboard_win::{formats as cf, raw, Clipboard};

    let Ok(_open) = Clipboard::new_attempts(10) else { return Look::Busy };
    if formats.skip.iter().any(|&f| raw::is_format_avail(f)) || !raw::is_format_avail(cf::CF_UNICODETEXT) {
        return Look::Skip;
    }
    if let Some(f) = formats.history.filter(|&f| raw::is_format_avail(f)) {
        let mut data = Vec::new();
        let read = raw::get_vec(f, &mut data).is_ok();
        if excluded_from_history(read.then_some(data.as_slice()))
            && history_mark_skips(remote_copies, win::clipboard_owner_exe)
        {
            return Look::Skip;
        }
    }
    match clipboard_win::get::<String, _>(cf::Unicode) {
        Ok(text) => Look::Text(text),
        Err(_) => Look::Busy,
    }
}

#[cfg(windows)]
fn watch_clipboard(app: AppHandle, watch: Arc<AtomicBool>, remote_copies: Arc<AtomicBool>) {
    use clipboard_win::{raw, Monitor};

    let mut monitor = match Monitor::new() {
        Ok(m) => m,
        Err(e) => {
            eprintln!("clipboard watcher failed to start: {e}");
            return;
        }
    };
    let formats = Formats {
        skip: DO_NOT_MONITOR.into_iter().filter_map(raw::register_format).map(|f| f.get()).collect(),
        history: raw::register_format(HISTORY_FORMAT).map(|f| f.get()),
    };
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
        // Every look checks the copy again, so one that changed meanwhile is never let through
        // unchecked. A copy still unreadable after the last look is skipped.
        let mut text = None;
        for n in 0..LOOKS {
            if n > 0 {
                std::thread::sleep(LOOK_AGAIN_AFTER);
            }
            match look(&formats, remote_copies.load(Ordering::SeqCst)) {
                Look::Text(t) => {
                    text = Some(t);
                    break;
                }
                Look::Skip => break,
                Look::Busy => {}
            }
        }
        let Some(text) = text.as_deref().and_then(translator_core::clip_candidate) else { continue };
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
        assert_eq!(parse_shortcut("Ctrl+Nope").unwrap_err().to_string(), "\"Ctrl+Nope\" isn't a valid shortcut");
        assert_eq!(parse_shortcut(" Ctrl+Nope ").unwrap_err(), ShortcutError::Invalid("Ctrl+Nope".into()));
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
    fn remote_relays_are_matched_by_file_name() {
        for exe in ["rdpclip.exe", "RDPCLIP.EXE", "mstsc.exe", "msrdc.exe"] {
            assert!(is_remote_relay(exe), "{exe}");
        }
        for exe in ["GameViewer.exe", "KeePass.exe", "rdpclip", "rdpclip.exe.bak", ""] {
            assert!(!is_remote_relay(exe), "{exe}");
        }
        assert_eq!(exe_name(r"C:\Windows\System32\rdpclip.exe"), "rdpclip.exe");
        assert_eq!(exe_name("rdpclip.exe"), "rdpclip.exe");
    }

    #[test]
    fn the_history_mark_skips_unless_remote_copies_are_on_and_remote_desktop_owns_the_clipboard() {
        let owner = |exe: Option<&'static str>| move || exe.map(str::to_string);
        assert!(history_mark_skips(false, owner(Some("rdpclip.exe"))));
        assert!(history_mark_skips(true, owner(Some("KeePass.exe"))));
        assert!(history_mark_skips(true, owner(None)));
        assert!(!history_mark_skips(true, owner(Some("rdpclip.exe"))));
        assert!(!history_mark_skips(true, owner(Some("mstsc.exe"))));
    }

    #[test]
    fn the_owner_is_not_looked_up_while_remote_copies_are_off() {
        assert!(history_mark_skips(false, || panic!("owner looked up")));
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
            swap_shortcut(&keys, Some(key("Ctrl+Alt+C")), Some(key("Ctrl+Shift+T")), " Ctrl+Shift+T ").unwrap_err().to_string(),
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
            register_saved(&taken, "Ctrl+Alt+C").map(|e| e.to_string()).as_deref(),
            Some("Can't use Ctrl+Alt+C: another app may already use it")
        );
        assert_eq!(
            register_saved(&taken, "Ctrl+Nope").map(|e| e.to_string()).as_deref(),
            Some("\"Ctrl+Nope\" isn't a valid shortcut")
        );
        assert_eq!(register_saved(&taken, ""), None);
        assert!(taken.registered.borrow().is_empty());
    }
}
