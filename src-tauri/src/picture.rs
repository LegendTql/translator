//! Picture commands: read a picture's text with Windows, translate its paragraphs, read and
//! translate it with an AI in one go, and save the translated picture.
//!
//! The page sends the picture as the raw request body. Pictures, their text and translations
//! never go into errors or logs.

use std::sync::Arc;

use tauri::http::HeaderMap;
use tauri::ipc::{InvokeBody, Request};
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use translator_core::engine::vision::{AiPicture, PictureTargets, VisionApi, VisionEngine};
use translator_core::picture::needs_translation;
use translator_core::{
    resolve_target, supported_sources, Detector, EngineError, EngineId, SecretStore, Settings, SourceChoice,
    TargetLang, Translator,
};

use crate::commands::{build_engine, AppState, CLAUDE_BASE_URL};
use crate::ocr::{self, ReadResult};

/// The largest picture the page may send (a file or a pasted picture).
pub(crate) const MAX_PICTURE_BYTES: usize = 20 * 1024 * 1024;
const NO_AI_ENGINE: &str = "Choose an AI engine for pictures in Settings › Pictures.";
const DEFAULT_FILE_NAME: &str = "translated.png";

/// Reads a PNG's text with the reader built into Windows; rects are in the PNG's pixels.
#[tauri::command(async)]
pub async fn picture_read(request: Request<'_>) -> Result<ReadResult, String> {
    let png = picture_bytes(request.body())?.to_vec();
    blocking(move || ocr::read(&png)).await
}

/// Translates the paragraphs that need it in one request. The others (no letters, or already in
/// the target language) and blank translations are `None`: the page leaves them as they are.
#[tauri::command(async)]
pub async fn picture_translate(
    state: State<'_, AppState>,
    engine: String,
    paragraphs: Vec<String>,
    source: SourceChoice,
    target: TargetLang,
) -> Result<Vec<Option<String>>, String> {
    let translator = translator_for(&state, &engine)?;
    let wanted = paragraphs_to_translate(&state.detector.read().unwrap(), &paragraphs, target);
    translate_paragraphs(translator, paragraphs, &wanted, source, target).await
}

/// Reads and translates a JPEG with the AI engine chosen in Settings › Pictures. Header
/// `x-target`: `auto`, or the tag of the target the user picked.
#[tauri::command(async)]
pub async fn picture_ai(state: State<'_, AppState>, request: Request<'_>) -> Result<AiPicture, String> {
    let jpeg = picture_bytes(request.body())?;
    let fixed = fixed_target(request.headers())?;
    let (engine, targets) = ai_job(&state, fixed)?;
    engine.read_and_translate(jpeg, &targets).await.map_err(|e| e.to_string())
}

/// Asks where to save a PNG, suggesting the name in header `x-file-name` (URL-encoded), and
/// writes it there. `false` when the user cancels. The page never gives a path.
#[tauri::command(async)]
pub async fn picture_save(window: WebviewWindow, request: Request<'_>) -> Result<bool, String> {
    let png = picture_bytes(request.body())?.to_vec();
    let name = save_file_name(request.headers());
    blocking(move || {
        let chosen = window
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("PNG", &["png"])
            .set_file_name(name)
            .blocking_save_file();
        let Some(path) = chosen else {
            return Ok(false);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        std::fs::write(path, &png).map_err(|e| format!("Couldn't save the picture: {e}"))?;
        Ok(true)
    })
    .await
}

/// Runs `f` on a thread meant for blocking work (Windows OCR, the Save dialog).
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

/// The picture in a raw-body command.
fn picture_bytes(body: &InvokeBody) -> Result<&[u8], String> {
    match body {
        InvokeBody::Raw(bytes) if bytes.len() > MAX_PICTURE_BYTES => Err("This picture is over 20 MB.".into()),
        InvokeBody::Raw(bytes) => Ok(bytes),
        InvokeBody::Json(_) => Err("The picture must be sent as bytes".into()),
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// `x-target`: `auto` (each source language gets its usual target) or a target tag.
fn fixed_target(headers: &HeaderMap) -> Result<Option<TargetLang>, String> {
    match header(headers, "x-target") {
        Some("auto") => Ok(None),
        Some(tag) => TargetLang::parse(tag).map(Some).ok_or_else(|| format!("unknown target language: {tag}")),
        None => Err("The target language is missing".into()),
    }
}

/// The suggested name from `x-file-name`, URL-decoded and cut to its last path component.
fn save_file_name(headers: &HeaderMap) -> String {
    let decoded = header(headers, "x-file-name")
        .and_then(|v| percent_encoding::percent_decode_str(v).decode_utf8().ok())
        .unwrap_or_default();
    let name = decoded.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    if name.is_empty() || name == "." || name == ".." {
        DEFAULT_FILE_NAME.into()
    } else {
        name.to_string()
    }
}

/// The engine for a picture's paragraphs, with a new HTTP client (see `AppState::client_for`).
fn translator_for(state: &AppState, engine: &str) -> Result<Arc<dyn Translator>, String> {
    let settings = state.settings.lock().unwrap();
    let client_for = |base_url: &str| state.client_for(&settings, base_url);
    build_engine(&settings, state.secrets.as_ref(), engine, &client_for)
}

fn paragraphs_to_translate(detector: &Detector, paragraphs: &[String], target: TargetLang) -> Vec<bool> {
    paragraphs.iter().map(|p| needs_translation(detector, p, target)).collect()
}

/// Sends the `wanted` paragraphs to the engine in one `translate_list` call; one result per paragraph.
async fn translate_paragraphs(
    engine: Arc<dyn Translator>,
    paragraphs: Vec<String>,
    wanted: &[bool],
    source: SourceChoice,
    target: TargetLang,
) -> Result<Vec<Option<String>>, String> {
    let items: Vec<String> = paragraphs.into_iter().zip(wanted).filter_map(|(p, &w)| w.then_some(p)).collect();
    let count = items.len();
    let translations = if count == 0 {
        Vec::new()
    } else {
        engine.translate_list(items, source, target).await.map_err(|e| e.to_string())?
    };
    if translations.len() != count {
        let reason = "the translations did not match the picture's paragraphs".to_string();
        return Err(EngineError::Api(engine.display_name(), reason).to_string());
    }
    let mut translations = translations.into_iter();
    Ok(wanted
        .iter()
        .map(|&w| if w { translations.next().filter(|t| !t.trim().is_empty()) } else { None })
        .collect())
}

fn ai_job(state: &AppState, fixed: Option<TargetLang>) -> Result<(VisionEngine, PictureTargets), String> {
    let settings = state.settings.lock().unwrap();
    let client_for = |base_url: &str| state.client_for(&settings, base_url);
    let engine = vision_engine(&settings, state.secrets.as_ref(), &client_for)?;
    Ok((engine, picture_targets(&settings, fixed)))
}

/// The engine in `settings.picture_ai_engine`: Claude, or an OpenAI-compatible profile.
fn vision_engine(
    s: &Settings,
    secrets: &dyn SecretStore,
    client_for: &dyn Fn(&str) -> Result<reqwest::Client, String>,
) -> Result<VisionEngine, String> {
    let id = s.picture_ai_engine.as_deref().ok_or(NO_AI_ENGINE)?;
    match id.parse::<EngineId>()? {
        EngineId::Claude => Ok(VisionEngine {
            api: VisionApi::Anthropic,
            name: "Claude".into(),
            base_url: CLAUDE_BASE_URL.into(),
            model: s.claude_model.clone(),
            api_key: secrets.get(id)?,
            client: client_for(CLAUDE_BASE_URL)?,
        }),
        EngineId::OpenAi(pid) => {
            let p = s.openai_profiles.iter().find(|p| p.id == pid).ok_or(NO_AI_ENGINE)?;
            Ok(VisionEngine {
                api: VisionApi::OpenAi,
                name: p.name.clone(),
                base_url: p.base_url.clone(),
                model: p.model.clone(),
                api_key: secrets.get(id)?,
                client: client_for(&p.base_url)?,
            })
        }
        _ => Err(NO_AI_ENGINE.into()),
    }
}

/// `fixed`, or else each source language's usual target.
fn picture_targets(s: &Settings, fixed: Option<TargetLang>) -> PictureTargets {
    let pairs = supported_sources().iter().map(|&l| (l, resolve_target(s, SourceChoice::Lang(l)))).collect();
    PictureTargets { fixed, pairs }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tauri::http::HeaderValue;
    use translator_core::{http_client, ChunkStream, MemorySecrets, OpenAiProfile, SourceLang, TranslateRequest};

    fn system_client(_: &str) -> Result<reqwest::Client, String> {
        http_client(None)
    }

    fn lang(code: &str) -> SourceLang {
        SourceLang::parse(code).unwrap()
    }

    fn tag(t: &str) -> TargetLang {
        TargetLang::parse(t).unwrap()
    }

    #[test]
    fn ai_engine_from_settings() {
        let secrets = MemorySecrets::default();
        secrets.set("claude", "claude-key").unwrap();
        // Reading with AI but no engine chosen yet.
        let none = Settings { picture_reader: "ai".into(), ..Default::default() };
        assert_eq!(
            vision_engine(&none, &secrets, &system_client).err().unwrap(),
            "Choose an AI engine for pictures in Settings › Pictures."
        );

        let claude = Settings {
            picture_ai_engine: Some("claude".into()),
            claude_model: "claude-test-model".into(),
            ..Default::default()
        };
        let e = vision_engine(&claude, &secrets, &system_client).unwrap();
        assert_eq!(e.api, VisionApi::Anthropic);
        assert_eq!(e.name, "Claude");
        assert_eq!(e.base_url, CLAUDE_BASE_URL);
        assert_eq!(e.model, "claude-test-model");
        assert_eq!(e.api_key.as_deref(), Some("claude-key"));

        let profile = |id: &str| OpenAiProfile {
            id: id.into(),
            name: format!("Profile {id}"),
            base_url: format!("http://localhost:1234/{id}"),
            model: format!("model-{id}"),
        };
        let openai = Settings {
            picture_ai_engine: Some("openai:x".into()),
            openai_profiles: vec![profile("w"), profile("x")],
            ..Default::default()
        };
        let e = vision_engine(&openai, &secrets, &system_client).unwrap();
        assert_eq!(e.api, VisionApi::OpenAi);
        assert_eq!(e.name, "Profile x");
        assert_eq!(e.base_url, "http://localhost:1234/x");
        assert_eq!(e.model, "model-x");
        // OpenAI-compatible servers may need no key.
        assert_eq!(e.api_key, None);
    }

    #[test]
    fn picture_targets_list_every_source_unless_fixed() {
        let s = Settings::default();
        let t = picture_targets(&s, None);
        assert_eq!(t.fixed, None);
        assert_eq!(t.pairs.len(), supported_sources().len());
        for (src, dst) in &t.pairs {
            assert_eq!(*dst, resolve_target(&s, SourceChoice::Lang(*src)));
        }
        assert_eq!(picture_targets(&s, Some(tag("en-US"))).fixed, Some(tag("en-US")));
    }

    #[test]
    fn rejects_json_body() {
        let json = InvokeBody::Json(serde_json::json!({ "picture": [1, 2, 3] }));
        assert!(picture_bytes(&json).is_err());
        let raw = InvokeBody::Raw(vec![1, 2, 3]);
        assert_eq!(picture_bytes(&raw).unwrap(), [1, 2, 3]);
    }

    #[test]
    fn rejects_oversized_body() {
        let big = InvokeBody::Raw(vec![0; MAX_PICTURE_BYTES + 1]);
        assert_eq!(picture_bytes(&big).unwrap_err(), "This picture is over 20 MB.");
        let limit = InvokeBody::Raw(vec![0; MAX_PICTURE_BYTES]);
        assert_eq!(picture_bytes(&limit).unwrap().len(), MAX_PICTURE_BYTES);
    }

    fn headers(name: &'static str, value: &'static str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(name, HeaderValue::from_static(value));
        h
    }

    #[test]
    fn target_header_is_auto_or_a_tag() {
        assert_eq!(fixed_target(&headers("x-target", "auto")).unwrap(), None);
        assert_eq!(fixed_target(&headers("x-target", "zh-Hans")).unwrap(), Some(tag("zh-Hans")));
        assert!(fixed_target(&headers("x-target", "xx")).is_err());
        assert!(fixed_target(&HeaderMap::new()).is_err());
    }

    #[test]
    fn file_name_header_is_decoded_and_cut_to_a_name() {
        let name = |v: &'static str| save_file_name(&headers("x-file-name", v));
        assert_eq!(name("shot%20%E6%88%AA%E5%9B%BE-translated.png"), "shot 截图-translated.png");
        assert_eq!(name("..%2F..%2Fevil-translated.png"), "evil-translated.png");
        assert_eq!(name("C%3A%5CUsers%5Cme%5Cx.png"), "x.png");
        assert_eq!(name("plain.png"), "plain.png");
        assert_eq!(name("dir%2F"), "translated.png");
        assert_eq!(name(".."), "translated.png");
        assert_eq!(save_file_name(&HeaderMap::new()), "translated.png");
    }

    /// Records the paragraphs it is asked to translate; `reply` gives each one's translation.
    struct Recorder {
        got: Mutex<Vec<Vec<String>>>,
        reply: fn(&str) -> String,
    }

    #[async_trait::async_trait]
    impl Translator for Recorder {
        fn display_name(&self) -> String {
            "Recorder".into()
        }
        fn needs_code_protection(&self) -> bool {
            false
        }
        async fn translate(&self, _: TranslateRequest) -> Result<ChunkStream, EngineError> {
            Err(EngineError::Api("Recorder".into(), "only lists are translated".into()))
        }
        async fn translate_list(
            &self,
            items: Vec<String>,
            _: SourceChoice,
            _: TargetLang,
        ) -> Result<Vec<String>, EngineError> {
            let out = items.iter().map(|i| (self.reply)(i)).collect();
            self.got.lock().unwrap().push(items);
            Ok(out)
        }
    }

    fn run(
        reply: fn(&str) -> String,
        paragraphs: &[&str],
        target: TargetLang,
    ) -> (Vec<Option<String>>, Vec<Vec<String>>) {
        let detector = Detector::new(&[lang("en"), lang("zh")]);
        let recorder = Arc::new(Recorder { got: Mutex::new(Vec::new()), reply });
        let paragraphs: Vec<String> = paragraphs.iter().map(|p| p.to_string()).collect();
        let wanted = paragraphs_to_translate(&detector, &paragraphs, target);
        let engine: Arc<dyn Translator> = recorder.clone();
        let out = futures::executor::block_on(translate_paragraphs(
            engine,
            paragraphs,
            &wanted,
            SourceChoice::Auto,
            target,
        ))
        .unwrap();
        let got = std::mem::take(&mut *recorder.got.lock().unwrap());
        (out, got)
    }

    #[test]
    fn translate_skips_paragraphs_in_target() {
        let english = "This is a simple English sentence about the weather today.";
        let more = "Another plain English sentence that the engine should translate.";
        let (out, got) = run(
            |p| if p.starts_with("This") { "天气".into() } else { " \n ".into() },
            &[english, "你好，世界，今天天气很好。", "12:30", more],
            tag("zh-Hans"),
        );
        // One call with only the English paragraphs, in order.
        assert_eq!(got, [vec![english.to_string(), more.to_string()]]);
        // Skipped paragraphs and a blank translation are left unpainted.
        assert_eq!(out, [Some("天气".to_string()), None, None, None]);
    }

    #[test]
    fn nothing_to_translate_makes_no_request() {
        let (out, got) = run(|_| "x".into(), &["你好，世界，今天天气很好。", "2026"], tag("zh-Hans"));
        assert!(got.is_empty());
        assert_eq!(out, [None, None]);
        let (out, got) = run(|_| "x".into(), &[], tag("zh-Hans"));
        assert!(got.is_empty());
        assert!(out.is_empty());
    }
}
