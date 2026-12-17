//! Tauri commands: settings, keys, languages, engines, fonts, detection and translation.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use futures::StreamExt;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use translator_core::engine::Route;
use translator_core::i18n::{self, Msg, UiLang};
use translator_core::run::{run_translation, Update};
use translator_core::settings::is_valid_font_name;
use translator_core::{
    http_client, load_settings, resolve_target, supported_sources, supported_targets, ClaudeEngine,
    DeeplEngine, Detection, Detector, EngineId, GoogleEngine, GoogleFreeEngine, Jobs, MtTranslator, OpenAiEngine,
    History, HistoryEntry, NewEntry, SecretStore, Settings, SourceChoice, TargetLang, TranslateRequest, Translator,
};

use crate::clipboard::{self, Hotkeys, ShortcutError};

pub(crate) const CLAUDE_BASE_URL: &str = "https://api.anthropic.com";
const GOOGLE_BASE_URL: &str = "https://translation.googleapis.com";
const GOOGLE_FREE_BASE_URL: &str = "https://translate.googleapis.com";
const DEEPSEEK_BASE_URL: &str = "https://api.deepseek.com/v1";
/// DeepL picks its host from the key at request time; both hosts are cloud, so either routes alike.
const DEEPL_BASE_URL: &str = "https://api.deepl.com";

pub struct AppState {
    pub(crate) settings_path: PathBuf,
    pub(crate) settings: Mutex<Settings>,
    pub(crate) detector: RwLock<Detector>,
    jobs: Jobs,
    pub(crate) secrets: Arc<dyn SecretStore>,
    /// Builds the HTTP client for a route; tests replace it to see which clients a job gets.
    connect: fn(&Route) -> Result<reqwest::Client, String>,
    /// "Translate copied text" is on; the clipboard watcher reads it on every copy.
    pub(crate) watch: Arc<AtomicBool>,
    /// Copies Remote Desktop brings over are translated too (`Settings::clipboard_remote`).
    pub(crate) remote_copies: Arc<AtomicBool>,
    /// Why the clipboard shortcut is not registered, shown in Settings; `None` when it is (or is empty).
    pub(crate) shortcut_error: Mutex<Option<ShortcutError>>,
    pub(crate) history_path: PathBuf,
    pub(crate) history: Mutex<History>,
}

impl AppState {
    /// Loads `settings.json` from `config_dir` (defaults if missing or invalid).
    pub fn new(config_dir: PathBuf, secrets: Arc<dyn SecretStore>) -> Self {
        let settings_path = config_dir.join("settings.json");
        let settings = load_settings(&settings_path);
        let history_path = config_dir.join("history.json");
        let history = History::load(&history_path);
        let detector = Detector::new(&settings.recognized_languages());
        let watch = Arc::new(AtomicBool::new(settings.clipboard_watch));
        let remote_copies = Arc::new(AtomicBool::new(settings.clipboard_remote));
        Self {
            settings_path,
            settings: Mutex::new(settings),
            detector: RwLock::new(detector),
            jobs: Jobs::new(),
            secrets,
            connect: Route::client,
            watch,
            remote_copies,
            shortcut_error: Mutex::new(None),
            history_path,
            history: Mutex::new(history),
        }
    }

    /// A new client for an engine at `base_url`, built per job: the system proxy is read when a
    /// client is built, and proxy tools switch it while the app runs. Local servers go direct.
    pub(crate) fn client_for(&self, settings: &Settings, base_url: &str) -> Result<reqwest::Client, String> {
        let route = Route::for_engine(base_url, settings.proxy());
        (self.connect)(&route).or_else(|e| match route {
            // A proxy that passed validation but does not build (e.g. a hand-edited file) must not
            // stop translations: fall back to the system proxy until it is fixed.
            Route::Manual(_) => {
                eprintln!("{e}; using the system proxy instead");
                (self.connect)(&Route::System)
            }
            _ => Err(e),
        })
    }

    fn has_key(&self, id: &str) -> bool {
        matches!(self.secrets.get(id), Ok(Some(k)) if !k.is_empty())
    }
}

/// True when the Windows interface language is Chinese (any `zh-*`).
#[cfg(windows)]
fn windows_ui_is_chinese() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    const LANG_CHINESE: u16 = 0x04;
    // SAFETY: takes no arguments and only returns the user's interface language id.
    let id = unsafe { GetUserDefaultUILanguage() };
    // The low 10 bits are the primary language.
    id & 0x3ff == LANG_CHINESE
}

/// Off Windows (dev builds) the interface is English unless chosen otherwise.
#[cfg(not(windows))]
fn windows_ui_is_chinese() -> bool {
    false
}

/// The interface language `s` asks for, with "Follow Windows" resolved.
pub(crate) fn ui_lang_for(s: &Settings) -> UiLang {
    i18n::resolve(&s.ui_language, windows_ui_is_chinese())
}

/// Makes Rust messages use the interface language in `s`: at startup and after every save.
pub(crate) fn apply_ui_language(s: &Settings) {
    i18n::set_ui_lang(ui_lang_for(s));
}

#[derive(Serialize)]
pub struct SettingsDto {
    #[serde(flatten)]
    settings: Settings,
    keys_set: HashMap<String, bool>,
    /// Not part of `Settings`, so it never reaches `settings.json`.
    shortcut_error: Option<String>,
    /// `ui_language` with "Follow Windows" resolved: `"en"` or `"zh-Hans"`. Not saved either.
    ui_language_resolved: &'static str,
}

#[derive(Serialize)]
pub struct SourceDto {
    code: &'static str,
    name: &'static str,
}

#[derive(Serialize)]
pub struct TargetDto {
    tag: &'static str,
    name: &'static str,
    base: &'static str,
}

#[derive(Serialize)]
pub struct LanguagesDto {
    sources: Vec<SourceDto>,
    targets: Vec<TargetDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineInfo {
    id: String,
    name: String,
    has_key: bool,
    needs_key: bool,
}

#[derive(Clone, Serialize)]
struct TranslationEvent {
    seq: u64,
    update: Update,
}

/// `(id, display name, needs key)` in dropdown order: google-free, claude, deepseek, openai:*,
/// google, deepl.
fn engine_entries(s: &Settings) -> Vec<(String, String, bool)> {
    let mut out = vec![
        (EngineId::GoogleFree.to_string(), Msg::GoogleFreeName.text().to_string(), false),
        (EngineId::Claude.to_string(), "Claude".to_string(), true),
    ];
    out.push((EngineId::DeepSeek.to_string(), "DeepSeek".to_string(), true));
    out.extend(s.openai_profiles.iter().map(|p| {
        (
            EngineId::OpenAi(p.id.clone()).to_string(),
            p.name.clone(),
            false,
        )
    }));
    out.push((EngineId::Google.to_string(), "Google Cloud".to_string(), true));
    out.push((EngineId::Deepl.to_string(), "DeepL".to_string(), true));
    out
}

/// `client_for` gives the HTTP client for the engine's base URL.
pub(crate) fn build_engine(
    s: &Settings,
    secrets: &dyn SecretStore,
    engine: &str,
    client_for: &dyn Fn(&str) -> Result<reqwest::Client, String>,
) -> Result<Arc<dyn Translator>, String> {
    let id: EngineId = engine.parse()?;
    // Free Google is keyless: a failing credential store must not block it.
    let api_key = match id {
        EngineId::GoogleFree => None,
        _ => secrets.get(engine)?,
    };
    Ok(match id {
        EngineId::Claude => Arc::new(ClaudeEngine {
            base_url: CLAUDE_BASE_URL.into(),
            model: s.claude_model.clone(),
            api_key,
            client: client_for(CLAUDE_BASE_URL)?,
        }),
        EngineId::DeepSeek => Arc::new(OpenAiEngine {
            name: "DeepSeek".into(),
            base_url: DEEPSEEK_BASE_URL.into(),
            model: s.deepseek_model.clone(),
            api_key,
            client: client_for(DEEPSEEK_BASE_URL)?,
        }),
        EngineId::OpenAi(pid) => {
            let p = s
                .openai_profiles
                .iter()
                .find(|p| p.id == pid)
                .ok_or_else(|| Msg::UnknownEngine.fill(&[("id", engine)]))?;
            Arc::new(OpenAiEngine {
                name: p.name.clone(),
                base_url: p.base_url.clone(),
                model: p.model.clone(),
                api_key,
                client: client_for(&p.base_url)?,
            })
        }
        EngineId::Google => Arc::new(MtTranslator(GoogleEngine {
            base_url: GOOGLE_BASE_URL.into(),
            api_key,
            client: client_for(GOOGLE_BASE_URL)?,
        })),
        EngineId::GoogleFree => Arc::new(MtTranslator(GoogleFreeEngine {
            base_url: GOOGLE_FREE_BASE_URL.into(),
            client: client_for(GOOGLE_FREE_BASE_URL)?,
            retry_delay: translator_core::engine::google_free::RETRY_DELAY,
        })),
        EngineId::Deepl => Arc::new(MtTranslator(DeeplEngine {
            base_url_override: None,
            api_key,
            client: client_for(DEEPL_BASE_URL)?,
        })),
    })
}

/// Builds the engine, with a new HTTP client, for a new job. On failure the running job is
/// cancelled too: its output belongs to an older request and must not keep streaming in.
fn engine_for_job(state: &AppState, engine: &str) -> Result<Arc<dyn Translator>, String> {
    let settings = state.settings.lock().unwrap();
    let client_for = |base_url: &str| state.client_for(&settings, base_url);
    build_engine(&settings, state.secrets.as_ref(), engine, &client_for)
        .inspect_err(|_| state.jobs.cancel_all())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsDto {
    settings_dto(&state)
}

fn settings_dto(state: &AppState) -> SettingsDto {
    let settings = state.settings.lock().unwrap().clone();
    let keys_set = engine_entries(&settings)
        .into_iter()
        .map(|(id, _, _)| {
            let set = state.has_key(&id);
            (id, set)
        })
        .collect();
    let shortcut_error = state.shortcut_error.lock().unwrap().as_ref().map(ToString::to_string);
    let ui_language_resolved = ui_lang_for(&settings).tag();
    SettingsDto { settings, keys_set, shortcut_error, ui_language_resolved }
}

/// On success the interface language of later Rust messages follows the saved settings.
#[tauri::command]
pub fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    save_with_shortcut(app.global_shortcut(), &state, settings)?;
    apply_ui_language(&state.settings.lock().unwrap());
    Ok(())
}

/// `apply_settings`, moving the clipboard shortcut first when it changed, or registering it again
/// when it is not registered (`shortcut_error`). The new shortcut is registered before saving: one
/// another app holds refuses the save and the old one is put back. If the save then fails, the old
/// shortcut is put back too.
fn save_with_shortcut(keys: &dyn Hotkeys, state: &AppState, settings: Settings) -> Result<(), String> {
    let old = state.settings.lock().unwrap().clipboard_shortcut.clone();
    let new = settings.clipboard_shortcut.clone();
    if new == old && state.shortcut_error.lock().unwrap().is_none() {
        return apply_settings(state, settings);
    }
    settings.validate().map_err(|e| e.to_string())?;
    let unchanged = new == old;
    let new_key = match clipboard::parse_shortcut(&new) {
        Ok(k) => k,
        // An unchanged shortcut that still fails is not a reason to refuse every other setting.
        Err(e) if unchanged => return keep_error_and_apply(state, settings, e),
        Err(e) => return Err(e.to_string()),
    };
    // Only a registered old shortcut is moved, and put back on failure. A hand-edited file may
    // hold one that never parsed, and startup may have failed to register it.
    let old_key = clipboard::parse_shortcut(&old).ok().flatten().filter(|&k| keys.is_registered(k));
    if let Err(e) = clipboard::swap_shortcut(keys, old_key, new_key, &new) {
        if unchanged {
            return keep_error_and_apply(state, settings, e);
        }
        return Err(e.to_string());
    }
    if let Err(e) = apply_settings(state, settings) {
        if let Err(back) = clipboard::swap_shortcut(keys, new_key, old_key, &old) {
            eprintln!("failed to restore the clipboard shortcut: {back}");
        }
        return Err(e);
    }
    *state.shortcut_error.lock().unwrap() = None;
    Ok(())
}

/// Saves while the unchanged shortcut is still not registered; Settings keeps showing why.
fn keep_error_and_apply(state: &AppState, settings: Settings, error: ShortcutError) -> Result<(), String> {
    apply_settings(state, settings)?;
    *state.shortcut_error.lock().unwrap() = Some(error);
    Ok(())
}

/// Validates, checks that an HTTP client builds with the new proxy setting, then saves and
/// applies. A proxy the client cannot use refuses the save, so a broken file is never written.
/// Jobs build their own clients from the settings (`engine_for_job`).
fn apply_settings(state: &AppState, settings: Settings) -> Result<(), String> {
    settings.validate().map_err(|e| e.to_string())?;
    http_client(settings.proxy())?;
    translator_core::save_settings(&state.settings_path, &settings).map_err(|e| e.to_string())?;
    *state.detector.write().unwrap() = Detector::new(&settings.recognized_languages());
    state.watch.store(settings.clipboard_watch, Ordering::SeqCst);
    state.remote_copies.store(settings.clipboard_remote, Ordering::SeqCst);
    *state.settings.lock().unwrap() = settings;
    Ok(())
}

/// Stores the key for an engine id; `None` or a blank key deletes it.
#[tauri::command]
pub fn set_api_key(
    state: State<'_, AppState>,
    engine: String,
    key: Option<String>,
) -> Result<(), String> {
    engine.parse::<EngineId>()?;
    match key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => state.secrets.set(&engine, k),
        None => state.secrets.delete(&engine),
    }
}

#[tauri::command]
pub fn list_languages() -> LanguagesDto {
    LanguagesDto {
        sources: supported_sources()
            .iter()
            .map(|s| SourceDto {
                code: s.code(),
                name: s.english_name(),
            })
            .collect(),
        targets: supported_targets()
            .iter()
            .map(|t| TargetDto {
                tag: t.tag(),
                name: t.display_name(),
                base: t.base().code(),
            })
            .collect(),
    }
}

#[tauri::command]
pub fn list_engines(state: State<'_, AppState>) -> Vec<EngineInfo> {
    let settings = state.settings.lock().unwrap().clone();
    engine_entries(&settings)
        .into_iter()
        .map(|(id, name, needs_key)| EngineInfo {
            has_key: state.has_key(&id),
            id,
            name,
            needs_key,
        })
        .collect()
}

/// Installed font families for Settings › Appearance. Runs off the main thread: reading the name
/// table of every system font file takes a moment.
#[tauri::command(async)]
pub fn list_fonts() -> Vec<String> {
    system_font_families()
}

/// The first (English, when there is one) family name of every system font face.
fn system_font_families() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    font_families(
        db.faces()
            .filter_map(|face| face.families.first().map(|(name, _)| name.clone()))
            .collect(),
    )
}

/// Trimmed, without blank names or names `validate()` would refuse, sorted case-insensitively and
/// deduplicated case-insensitively (CSS matches family names without regard to case).
fn font_families(names: Vec<String>) -> Vec<String> {
    let mut families: Vec<String> = names
        .into_iter()
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty() && is_valid_font_name(n))
        .collect();
    families.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
    families.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
    families
}

/// Runs off the main thread: detection over long text takes a moment.
#[tauri::command(async)]
pub fn detect(state: State<'_, AppState>, text: String) -> Detection {
    state.detector.read().unwrap().detect(&text)
}

#[tauri::command]
pub fn resolve(state: State<'_, AppState>, source: SourceChoice) -> TargetLang {
    resolve_target(&state.settings.lock().unwrap(), source)
}

/// Starts job `seq` (cancelling the previous one) and returns at once; progress
/// arrives as `"translation"` events with payload `{ seq, update }`.
#[tauri::command]
pub fn translate(
    app: AppHandle,
    state: State<'_, AppState>,
    seq: u64,
    engine: String,
    text: String,
    source: SourceChoice,
    target: TargetLang,
) -> Result<(), String> {
    let engine = engine_for_job(&state, &engine)?;
    let cancel = state.jobs.start(seq);
    let req = TranslateRequest {
        text,
        source,
        target,
    };
    tauri::async_runtime::spawn(async move {
        let updates = run_translation(engine, req, cancel);
        let mut updates = std::pin::pin!(updates);
        while let Some(update) = updates.next().await {
            if let Err(e) = app.emit("translation", TranslationEvent { seq, update }) {
                eprintln!("failed to emit translation update: {e}");
            }
        }
    });
    Ok(())
}

/// Turns "Translate copied text" on or off from the footer; saved at once.
#[tauri::command]
pub fn set_clipboard_watch(app: AppHandle, state: State<'_, AppState>, on: bool) -> Result<(), String> {
    clipboard::set_watch(&state, on)?;
    clipboard::emit_watch(&app, on);
    Ok(())
}

#[tauri::command]
pub fn cancel(state: State<'_, AppState>) {
    state.jobs.cancel_all();
}

#[tauri::command]
pub fn set_last_engine(state: State<'_, AppState>, engine: String) {
    let mut settings = state.settings.lock().unwrap();
    settings.last_engine = Some(engine);
    if let Err(e) = translator_core::save_settings(&state.settings_path, &settings) {
        eprintln!("failed to save last engine: {e}");
    }
}

/// The history commands run off the main thread: saving rewrites the whole file, which is slow for a big history.
#[tauri::command(async)]
pub fn history_list(state: State<'_, AppState>) -> Vec<HistoryEntry> {
    state.history.lock().unwrap().entries().to_vec()
}

#[tauri::command(async)]
pub fn history_save(state: State<'_, AppState>, entry: NewEntry) -> Result<HistoryEntry, String> {
    save_history_entry(&state, entry)
}

#[tauri::command(async)]
pub fn history_star(state: State<'_, AppState>, id: String, starred: bool) -> Result<(), String> {
    star_history_entry(&state, &id, starred)
}

#[tauri::command(async)]
pub fn history_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    delete_history_entry(&state, &id)
}

/// Applies `change` to a copy of the history and writes it; memory is replaced only after the
/// write succeeds, so a failed write leaves the history unchanged.
fn change_history<T>(state: &AppState, change: impl FnOnce(&mut History) -> Result<T, String>) -> Result<T, String> {
    let mut guard = state.history.lock().unwrap();
    let mut next = guard.clone();
    let out = change(&mut next)?;
    next.save(&state.history_path).map_err(|e| e.to_string())?;
    *guard = next;
    Ok(out)
}

fn save_history_entry(state: &AppState, entry: NewEntry) -> Result<HistoryEntry, String> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    change_history(state, |h| h.add(entry, now_ms).map_err(|e| e.to_string()))
}

fn star_history_entry(state: &AppState, id: &str, starred: bool) -> Result<(), String> {
    change_history(state, |h| {
        if h.set_starred(id, starred) { Ok(()) } else { Err(Msg::HistoryEntryGone.text().into()) }
    })
}

fn delete_history_entry(state: &AppState, id: &str) -> Result<(), String> {
    let mut guard = state.history.lock().unwrap();
    let mut next = guard.clone();
    if !next.delete(id) {
        return Ok(());
    }
    next.save(&state.history_path).map_err(|e| e.to_string())?;
    *guard = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::tests::FakeKeys;
    use std::cell::RefCell;
    use translator_core::{MemorySecrets, OpenAiProfile};

    fn system_client(_: &str) -> Result<reqwest::Client, String> {
        http_client(None)
    }

    thread_local! {
        /// The routes `logging_connect` built clients for, on this test's thread.
        static BUILT: RefCell<Vec<Route>> = const { RefCell::new(Vec::new()) };
    }
    fn logging_connect(route: &Route) -> Result<reqwest::Client, String> {
        BUILT.with(|b| b.borrow_mut().push(route.clone()));
        route.client()
    }
    fn take_built() -> Vec<Route> {
        BUILT.with(|b| std::mem::take(&mut *b.borrow_mut()))
    }
    fn logging_state(settings: Settings) -> AppState {
        let dir = std::env::temp_dir().join("translator-commands-test-missing");
        let mut state = AppState::new(dir, Arc::new(MemorySecrets::default()));
        state.connect = logging_connect;
        *state.settings.lock().unwrap() = settings;
        take_built();
        state
    }

    #[test]
    fn without_a_manual_proxy_every_job_gets_a_new_system_proxy_client() {
        // Proxy tools switch the Windows proxy while the app runs; it is read when a client is
        // built, so a client from startup (or from the previous job) would miss the switch.
        let state = logging_state(Settings::default());
        engine_for_job(&state, "google-free").unwrap();
        engine_for_job(&state, "google-free").unwrap();
        engine_for_job(&state, "claude").unwrap();
        assert_eq!(take_built(), [Route::System, Route::System, Route::System]);
    }

    #[test]
    fn local_profiles_get_a_direct_client_even_with_a_manual_proxy() {
        let profile = |id: &str, base_url: &str| OpenAiProfile {
            id: id.into(),
            name: id.into(),
            base_url: base_url.into(),
            model: "m".into(),
        };
        let proxy = "http://127.0.0.1:8080";
        let state = logging_state(Settings {
            proxy_url: Some(proxy.into()),
            openai_profiles: vec![
                profile("ollama", "http://localhost:11434/v1"),
                profile("lan", "http://127.0.0.2:1234/v1"),
                profile("cloud", "https://api.example.com/v1"),
            ],
            ..Default::default()
        });
        for id in ["openai:ollama", "openai:lan"] {
            engine_for_job(&state, id).unwrap();
            assert_eq!(take_built(), [Route::Direct], "{id}");
        }
        engine_for_job(&state, "openai:cloud").unwrap();
        engine_for_job(&state, "claude").unwrap();
        assert_eq!(take_built(), [Route::Manual(proxy.into()), Route::Manual(proxy.into())]);
        // Without the manual proxy, local servers still skip the system proxy.
        state.settings.lock().unwrap().proxy_url = None;
        engine_for_job(&state, "openai:lan").unwrap();
        assert_eq!(take_built(), [Route::Direct]);
    }

    #[test]
    fn a_manual_proxy_that_does_not_build_falls_back_to_the_system_proxy() {
        // validate() accepts it (scheme and host look fine) but the client cannot use it.
        let state = logging_state(Settings { proxy_url: Some("http://user:pa/ss@host:1".into()), ..Default::default() });
        engine_for_job(&state, "google-free").unwrap();
        assert_eq!(take_built(), [Route::Manual("http://user:pa/ss@host:1".into()), Route::System]);
    }

    #[test]
    fn failed_engine_build_cancels_the_running_job() {
        let dir = std::env::temp_dir().join("translator-commands-test-missing");
        let state = AppState::new(dir, Arc::new(MemorySecrets::default()));
        let running = state.jobs.start(1);
        assert!(engine_for_job(&state, "openai:gone").is_err());
        assert!(running.is_cancelled());
    }

    #[test]
    fn successful_engine_build_leaves_the_job_to_start() {
        let dir = std::env::temp_dir().join("translator-commands-test-missing");
        let state = AppState::new(dir, Arc::new(MemorySecrets::default()));
        let running = state.jobs.start(1);
        assert!(engine_for_job(&state, "claude").is_ok());
        assert!(!running.is_cancelled());
    }

    #[test]
    fn unusable_proxy_refuses_the_save() {
        let dir = std::env::temp_dir().join(format!("translator-commands-test-proxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        let bad = Settings { proxy_url: Some("http://user:s3cret@[bad".into()), ..Default::default() };
        let e = apply_settings(&state, bad).unwrap_err();
        assert!(e.starts_with("Proxy "), "{e}");
        assert!(!e.contains("s3cret"), "{e}");
        assert!(!dir.join("settings.json").exists());
        assert_eq!(state.settings.lock().unwrap().proxy_url, None);

        let wrong_scheme = Settings { proxy_url: Some("ftp://h:21".into()), ..Default::default() };
        assert_eq!(
            apply_settings(&state, wrong_scheme).unwrap_err(),
            "Proxy must start with http://, https:// or socks5://"
        );

        let good = Settings { proxy_url: Some("socks5://127.0.0.1:1080".into()), ..Default::default() };
        apply_settings(&state, good).unwrap();
        assert_eq!(state.settings.lock().unwrap().proxy(), Some("socks5://127.0.0.1:1080"));
        assert!(dir.join("settings.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_state(name: &str) -> (PathBuf, AppState) {
        let dir = std::env::temp_dir().join(format!("translator-commands-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        (dir, state)
    }

    fn new_entry(text: &str) -> NewEntry {
        NewEntry {
            source_text: text.into(),
            output: "out".into(),
            source: "en".into(),
            target: "zh-Hans".into(),
            engine: "google-free".into(),
            from_picture: false,
        }
    }

    #[test]
    fn history_save_writes_file_and_list_returns_it() {
        let (dir, state) = temp_state("history-save");
        let saved = save_history_entry(&state, new_entry("hello")).unwrap();
        assert_eq!(state.history.lock().unwrap().entries(), std::slice::from_ref(&saved));
        let on_disk = History::load(&dir.join("history.json"));
        assert_eq!(on_disk.entries(), [saved]);
        assert!(save_history_entry(&state, new_entry("  ")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_star_unknown_id_errors() {
        let (dir, state) = temp_state("history-star");
        assert_eq!(
            star_history_entry(&state, "nope", true).unwrap_err(),
            "That history entry no longer exists"
        );
        let saved = save_history_entry(&state, new_entry("hello")).unwrap();
        star_history_entry(&state, &saved.id, true).unwrap();
        assert!(History::load(&dir.join("history.json")).entries()[0].starred);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_delete_unknown_id_is_ok() {
        let (dir, state) = temp_state("history-delete");
        let saved = save_history_entry(&state, new_entry("hello")).unwrap();
        delete_history_entry(&state, "nope").unwrap();
        assert_eq!(state.history.lock().unwrap().entries().len(), 1);
        delete_history_entry(&state, &saved.id).unwrap();
        assert!(state.history.lock().unwrap().entries().is_empty());
        assert!(History::load(&dir.join("history.json")).entries().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_loaded_from_config_dir_on_new() {
        let (dir, state) = temp_state("history-load");
        save_history_entry(&state, new_entry("hello")).unwrap();
        let again = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        assert_eq!(again.history.lock().unwrap().entries().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn get_settings_serialises_shortcut_error_but_never_saves_it() {
        let (dir, state) = temp_state("shortcut-error");
        let json = serde_json::to_value(settings_dto(&state)).unwrap();
        assert_eq!(json["shortcut_error"], serde_json::Value::Null);
        assert_eq!(json["clipboard_shortcut"], "Ctrl+Alt+T");

        let msg = "Can't use Ctrl+Alt+T: another app may already use it";
        *state.shortcut_error.lock().unwrap() = Some(ShortcutError::Taken("Ctrl+Alt+T".into()));
        let dto = settings_dto(&state);
        assert_eq!(serde_json::to_value(&dto).unwrap()["shortcut_error"], msg);
        // The UI saves what it got back; the error is not a setting.
        apply_settings(&state, dto.settings).unwrap();
        let saved = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(!saved.contains("shortcut_error"), "{saved}");
        assert!(!saved.contains("ui_language_resolved"), "{saved}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_carry_the_resolved_interface_language() {
        let (dir, state) = temp_state("ui-language");
        for (setting, resolved) in [("en", "en"), ("zh-Hans", "zh-Hans")] {
            state.settings.lock().unwrap().ui_language = setting.into();
            let json = serde_json::to_value(settings_dto(&state)).unwrap();
            assert_eq!(json["ui_language"], setting);
            assert_eq!(json["ui_language_resolved"], resolved);
        }
        state.settings.lock().unwrap().ui_language = "system".into();
        let follow = if windows_ui_is_chinese() { "zh-Hans" } else { "en" };
        assert_eq!(serde_json::to_value(settings_dto(&state)).unwrap()["ui_language_resolved"], follow);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_settings_switches_the_watcher() {
        let (dir, state) = temp_state("watch");
        apply_settings(&state, Settings { clipboard_watch: true, clipboard_remote: true, ..Default::default() }).unwrap();
        assert!(state.watch.load(Ordering::SeqCst));
        assert!(state.remote_copies.load(Ordering::SeqCst));
        apply_settings(&state, Settings::default()).unwrap();
        assert!(!state.watch.load(Ordering::SeqCst));
        assert!(!state.remote_copies.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remote_copies_follow_the_saved_setting_at_startup() {
        let (dir, state) = temp_state("remote-startup");
        assert!(!state.remote_copies.load(Ordering::SeqCst));
        apply_settings(&state, Settings { clipboard_remote: true, ..Default::default() }).unwrap();
        let again = AppState::new(dir.clone(), Arc::new(MemorySecrets::default()));
        assert!(again.remote_copies.load(Ordering::SeqCst));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn with_shortcut(s: &str) -> Settings {
        Settings { clipboard_shortcut: s.into(), ..Default::default() }
    }

    #[test]
    fn a_changed_shortcut_is_moved_saved_and_clears_the_error() {
        let (dir, state) = temp_state("swap");
        *state.shortcut_error.lock().unwrap() = Some(ShortcutError::Taken("Ctrl+Alt+T".into()));
        let keys = FakeKeys::holding(&["Ctrl+Alt+T"]);
        save_with_shortcut(&keys, &state, with_shortcut("Ctrl+Shift+T")).unwrap();
        assert!(keys.has("Ctrl+Shift+T") && !keys.has("Ctrl+Alt+T"));
        assert_eq!(*state.shortcut_error.lock().unwrap(), None);
        assert_eq!(translator_core::load_settings(&dir.join("settings.json")).clipboard_shortcut, "Ctrl+Shift+T");
        // Unchanged: the shortcut is left alone.
        let untouched = FakeKeys::default();
        save_with_shortcut(&untouched, &state, with_shortcut("Ctrl+Shift+T")).unwrap();
        assert!(untouched.registered.borrow().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_retries_a_shortcut_that_failed_at_startup() {
        let (dir, state) = temp_state("retry");
        let error = ShortcutError::Taken("Ctrl+Alt+T".into());
        *state.shortcut_error.lock().unwrap() = Some(error.clone());
        // Still taken: the save goes through, the error is kept and the shortcut stays unregistered.
        let taken = FakeKeys::default().taking("Ctrl+Alt+T");
        save_with_shortcut(&taken, &state, Settings::default()).unwrap();
        assert_eq!(*state.shortcut_error.lock().unwrap(), Some(error));
        assert!(taken.registered.borrow().is_empty());
        assert!(dir.join("settings.json").exists());
        // The other app let it go: the same shortcut registers, the save goes through.
        let free = FakeKeys::default();
        save_with_shortcut(&free, &state, Settings::default()).unwrap();
        assert!(free.has("Ctrl+Alt+T"));
        assert_eq!(*state.shortcut_error.lock().unwrap(), None);
        assert!(dir.join("settings.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unchanged_shortcut_that_does_not_parse_does_not_block_other_settings() {
        let (dir, state) = temp_state("unparsable");
        state.settings.lock().unwrap().clipboard_shortcut = "Ctrl+Nope".into();
        *state.shortcut_error.lock().unwrap() = Some(ShortcutError::Invalid("Ctrl+Nope".into()));
        let keys = FakeKeys::default();
        let s = Settings { debounce_ms: 700, ..with_shortcut("Ctrl+Nope") };
        save_with_shortcut(&keys, &state, s).unwrap();
        assert_eq!(
            state.shortcut_error.lock().unwrap().as_ref().map(ToString::to_string).as_deref(),
            Some("\"Ctrl+Nope\" isn't a valid shortcut")
        );
        assert_eq!(translator_core::load_settings(&dir.join("settings.json")).debounce_ms, 700);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_taken_shortcut_refuses_the_save() {
        let (dir, state) = temp_state("taken");
        let keys = FakeKeys::holding(&["Ctrl+Alt+T"]).taking("Ctrl+Shift+T");
        assert_eq!(
            save_with_shortcut(&keys, &state, with_shortcut("Ctrl+Shift+T")).unwrap_err(),
            "Can't use Ctrl+Shift+T: another app may already use it"
        );
        assert!(keys.has("Ctrl+Alt+T") && !keys.has("Ctrl+Shift+T"));
        assert!(!dir.join("settings.json").exists());
        assert_eq!(state.settings.lock().unwrap().clipboard_shortcut, "Ctrl+Alt+T");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_invalid_shortcut_refuses_the_save_and_keeps_the_old_one() {
        let (dir, state) = temp_state("invalid");
        let keys = FakeKeys::holding(&["Ctrl+Alt+T"]);
        assert_eq!(
            save_with_shortcut(&keys, &state, with_shortcut("Ctrl+Nope")).unwrap_err(),
            "\"Ctrl+Nope\" isn't a valid shortcut"
        );
        assert_eq!(
            save_with_shortcut(&keys, &state, with_shortcut(&"A".repeat(51))).unwrap_err(),
            "Shortcut must be at most 50 characters with no control characters"
        );
        assert!(keys.has("Ctrl+Alt+T"));
        assert!(!dir.join("settings.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_save_puts_the_old_shortcut_back() {
        let (dir, mut state) = temp_state("save-fails");
        // The settings "file" is a directory: the write fails, after the swap.
        std::fs::create_dir_all(&dir).unwrap();
        state.settings_path = dir.clone();
        let keys = FakeKeys::holding(&["Ctrl+Alt+T"]);
        assert!(save_with_shortcut(&keys, &state, with_shortcut("Ctrl+Shift+T")).is_err());
        assert!(keys.has("Ctrl+Alt+T") && !keys.has("Ctrl+Shift+T"));
        assert_eq!(state.settings.lock().unwrap().clipboard_shortcut, "Ctrl+Alt+T");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(dir.with_extension("tmp"));
    }

    #[test]
    fn a_failed_save_does_not_grab_an_old_shortcut_that_was_never_registered() {
        let (dir, mut state) = temp_state("save-fails-unregistered");
        std::fs::create_dir_all(&dir).unwrap();
        state.settings_path = dir.clone();
        // Startup could not register Ctrl+Alt+T.
        let keys = FakeKeys::default();
        assert!(save_with_shortcut(&keys, &state, with_shortcut("Ctrl+Shift+T")).is_err());
        assert!(keys.registered.borrow().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(dir.with_extension("tmp"));
    }

    #[test]
    fn free_google_is_first_and_keyless() {
        let entries = engine_entries(&Settings::default());
        assert_eq!(entries[0], ("google-free".to_string(), "Google Translate (free)".to_string(), false));
        assert!(entries.contains(&("google".to_string(), "Google Cloud".to_string(), true)));
        let secrets = MemorySecrets::default();
        assert!(build_engine(&Settings::default(), &secrets, "google-free", &system_client).is_ok());
    }

    /// A Credential Manager that fails every call.
    struct BrokenSecrets;
    impl SecretStore for BrokenSecrets {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            Err("credential store unavailable".into())
        }
        fn set(&self, _: &str, _: &str) -> Result<(), String> {
            Err("credential store unavailable".into())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            Err("credential store unavailable".into())
        }
    }

    #[test]
    fn free_google_does_not_read_the_secret_store() {
        let s = Settings::default();
        assert!(build_engine(&s, &BrokenSecrets, "google-free", &system_client).is_ok());
        assert!(build_engine(&s, &BrokenSecrets, "claude", &system_client).is_err());
    }

    #[test]
    fn font_families_are_sorted_case_insensitively_and_unique() {
        let names = ["segoe UI", "Arial", "Segoe UI", "arial", "Bahnschrift", "Arial", " ", "", "Bad;Name", "Cascadia Code", "  Consolas "]
            .map(String::from)
            .to_vec();
        assert_eq!(font_families(names), ["Arial", "Bahnschrift", "Cascadia Code", "Consolas", "Segoe UI"]);
        assert!(font_families(Vec::new()).is_empty());
    }

    #[test]
    fn list_fonts_reads_the_installed_families() {
        let fonts = system_font_families();
        // Sorted and unique, whatever is installed.
        assert_eq!(font_families(fonts.clone()), fonts);
        // Every Windows install (the CI runner too) has fonts; other systems may have none.
        if cfg!(windows) {
            assert!(!fonts.is_empty());
            assert!(fonts.iter().any(|f| f == "Arial" || f == "Segoe UI"), "{fonts:?}");
        }
    }
}
