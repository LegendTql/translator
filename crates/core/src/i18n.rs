//! The interface language, and the messages Rust shows the user in each language.
//!
//! The language is process-wide: the app sets it from Settings at startup and on every save, and
//! a message is put into words when it is shown, so a change applies to every later message.

use std::sync::atomic::{AtomicU8, Ordering};

/// An interface language the app has text for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiLang {
    En,
    ZhHans,
}

impl UiLang {
    /// The tag the UI uses: `"en"` or `"zh-Hans"`.
    pub fn tag(self) -> &'static str {
        match self {
            UiLang::En => "en",
            UiLang::ZhHans => "zh-Hans",
        }
    }
}

/// The values `Settings::ui_language` accepts: follow Windows, or a fixed language.
pub const UI_LANGUAGE_SETTINGS: [&str; 3] = ["system", "en", "zh-Hans"];

static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_ui_lang(l: UiLang) {
    LANG.store(l as u8, Ordering::Relaxed);
}

/// The current interface language; English until the app sets it.
pub fn ui_lang() -> UiLang {
    match LANG.load(Ordering::Relaxed) {
        1 => UiLang::ZhHans,
        _ => UiLang::En,
    }
}

/// The language for a `ui_language` setting. `"system"` (and anything else) is Chinese when the
/// Windows interface language is Chinese, English otherwise.
pub fn resolve(setting: &str, system_is_chinese: bool) -> UiLang {
    match setting {
        "en" => UiLang::En,
        "zh-Hans" => UiLang::ZhHans,
        _ if system_is_chinese => UiLang::ZhHans,
        _ => UiLang::En,
    }
}

/// `template` with each `{name}` replaced by its value in `args`, in one pass (a value is never
/// searched for parameters). Unknown names are left as they are.
pub fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after
            .find('}')
            .and_then(|close| args.iter().find(|(k, _)| *k == &after[..close]).map(|(_, v)| (close, *v)));
        match value {
            Some((close, v)) => {
                out.push_str(v);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

macro_rules! messages {
    ($($name:ident => $en:literal, $zh:literal;)*) => {
        /// A message Rust shows the user. Parameters are written `{name}`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Msg {
            $($name,)*
        }

        impl Msg {
            pub const ALL: &'static [Msg] = &[$(Msg::$name,)*];

            pub fn text_in(self, l: UiLang) -> &'static str {
                match (self, l) {
                    $(
                        (Msg::$name, UiLang::En) => $en,
                        (Msg::$name, UiLang::ZhHans) => $zh,
                    )*
                }
            }
        }
    };
}

impl Msg {
    /// The message in the current language.
    pub fn text(self) -> &'static str {
        self.text_in(ui_lang())
    }

    /// The message in the current language with its parameters filled in.
    pub fn fill(self, args: &[(&str, &str)]) -> String {
        self.fill_in(ui_lang(), args)
    }

    pub fn fill_in(self, l: UiLang, args: &[(&str, &str)]) -> String {
        fill(self.text_in(l), args)
    }

    /// True when `s` is this message (without parameters) in any language.
    pub fn is(self, s: &str) -> bool {
        [UiLang::En, UiLang::ZhHans].iter().any(|&l| self.text_in(l) == s)
    }
}

messages! {
    // Engines.
    MissingKey => "No API key set for {engine} — open Settings", "尚未设置 {engine} 的 API 密钥，请打开设置填写";
    InvalidKey => "Invalid API key for {engine} — open Settings", "{engine} 的 API 密钥无效，请打开设置检查";
    RateLimited => "{engine} rate limit reached — try again shortly", "{engine} 请求过于频繁，请稍后再试";
    UnreachableLocal => "Can't reach {url} — is the server running?", "无法连接 {url}，服务器是否已启动？";
    UnreachableCloud => "Can't reach {url} — check your internet connection or proxy (Settings › Network)",
        "无法连接 {url}，请检查网络连接或代理（设置 › 网络）";
    Timeout => "{engine} did not respond in time", "{engine} 响应超时";
    TooLong => "Text too long (max 20,000 characters)", "文本过长（最多 20,000 个字符）";
    ApiError => "{engine} error: {message}", "{engine} 出错：{message}";
    Interrupted => "Connection to {engine} was interrupted", "与 {engine} 的连接中断了";
    Unavailable => "{engine} is unavailable right now — try again later or switch engine (Ctrl+E)",
        "{engine} 暂时无法使用，请稍后再试或切换引擎（Ctrl+E）";
    UnexpectedResponse => "unexpected response", "返回内容异常";
    UnknownError => "unknown error", "未知错误";
    QuotaUsedUp => "monthly character quota used up", "本月字符额度已用完";
    ReplyNotUnderstood => "the reply could not be understood", "无法解析返回的内容";
    ReplyCutOff => "the reply was cut off", "回复被截断了";
    TranslationCutOff => "the translation was cut off", "译文被截断了";
    SplitFailed => "Couldn't keep the picture's paragraphs apart in the translation. Try again or use another engine.",
        "翻译时无法把图片中的各段文字分开。请重试，或换用其他引擎。";
    NoImageModel => "{engine} can't read pictures with this model. Choose a model that accepts images.",
        "{engine} 当前的模型无法读取图片。请选择支持图片的模型。";
    UnknownEngine => "unknown engine id: {id}", "未知的引擎：{id}";
    GoogleFreeName => "Google Translate (free)", "Google 翻译（免费）";
    ProxyNotUrl => "Proxy is not a valid URL — if the password contains / ? # or @, percent-encode it",
        "代理地址不是有效的 URL。如果密码中含有 / ? # 或 @，请先对其进行百分号编码";
    NetworkSetupFailed => "Could not set up the network connection: {error}", "无法建立网络连接：{error}";
    InlineCodeChanged => "Some inline code may have changed: {code}", "部分行内代码可能被改动了：{code}";
    CodeBlockMoved => "A code block was moved to the end", "有代码块被移到了末尾";
    FormulaMoved => "A formula was moved to the end", "有公式被移到了末尾";

    // Settings.
    DuplicateRule => "{source} has more than one rule", "{source} 的规则重复了";
    SelfRule => "Rule {source} → {target} translates a language into itself", "规则 {source} → {target} 的原文和译文是同一种语言";
    FallbacksSameLanguage => "The two fallback targets must be different languages", "两个备用语言必须是不同的语言";
    DebounceOutOfRange => "Debounce must be between 200 and 5000 ms", "自动翻译延迟必须在 200 到 5000 毫秒之间";
    IncompleteProfile => "OpenAI-compatible profile \"{name}\" needs a name, base URL and model",
        "OpenAI 兼容配置“{name}”需要填写名称、Base URL 和模型";
    EmptyDeepSeekModel => "DeepSeek model can't be empty", "DeepSeek 模型不能为空";
    InvalidProxy => "Proxy must start with http://, https:// or socks5://", "代理地址必须以 http://、https:// 或 socks5:// 开头";
    InvalidThemeMode => "Theme must be system, light or dark", "颜色模式只能是跟随系统、浅色或深色";
    InvalidAccent => "Accent must be a colour like #0A64D6", "强调色必须是 #0A64D6 这样的颜色值";
    FontSizeOutOfRange => "Text size must be between 12 and 20", "字号必须在 12 到 20 之间";
    InvalidLayout => "Layout must be stacked or side", "布局只能是上下或左右";
    InvalidFontName => "Font name contains characters that aren't allowed", "字体名称中含有不允许的字符";
    InvalidShortcut => "Shortcut must be at most 50 characters with no control characters", "快捷键最多 50 个字符，且不能含有控制字符";
    InvalidPictureReader => "Picture reader must be windows or ai", "文字识别方式只能是 Windows 或 AI";
    InvalidPictureEngine => "The picture AI engine must be Claude or an OpenAI-compatible profile that exists",
        "图片 AI 引擎必须是 Claude 或一个已有的 OpenAI 兼容配置";
    InvalidUiLanguage => "Interface language must be system, en or zh-Hans", "界面语言只能是跟随系统、English 或简体中文";
    SettingsWriteFailed => "Could not write settings: {error}", "无法保存设置：{error}";

    // History.
    HistoryEmpty => "Nothing to save: the text or its translation is empty", "没有可保存的内容：原文或译文为空";
    HistoryUnreadable => "History couldn't be read, so it was not overwritten", "无法读取历史记录，为避免丢失数据，未写入";
    HistoryEntryGone => "That history entry no longer exists", "这条历史记录已不存在";

    // Pictures.
    PictureTooLarge => "The picture is too large to send.", "图片太大，无法发送。";
    NoPictureAiEngine => "Choose an AI engine for pictures in Settings › Pictures.", "请在“设置 › 图片”中选择识别图片用的 AI 引擎。";
    PictureSaveFailed => "Couldn't save the picture: {error}", "无法保存图片：{error}";
    PictureNotBytes => "The picture must be sent as bytes", "图片必须以字节形式发送";
    TargetMissing => "The target language is missing", "缺少目标语言";
    UnknownTarget => "unknown target language: {tag}", "未知的目标语言：{tag}";
    TranslationsMismatch => "the translations did not match the picture's paragraphs", "译文与图片中的段落对不上";
    OcrNeedsWindows => "Reading pictures needs Windows", "识别图片需要 Windows";
    NotAPicture => "This file isn't a picture the app can open.", "这个文件不是本应用能打开的图片。";
    OcrFailed => "Windows couldn't read this picture: {error}", "Windows 无法识别这张图片：{error}";

    // Clipboard and its shortcut.
    ShortcutInvalid => "\"{shortcut}\" isn't a valid shortcut", "“{shortcut}”不是有效的快捷键";
    ShortcutTaken => "Can't use {shortcut}: another app may already use it", "无法使用 {shortcut}：它可能已被其他应用占用";
    ClipboardOn => "Clipboard translation: on", "剪贴板翻译：已开启";
    ClipboardOff => "Clipboard translation: off", "剪贴板翻译：已关闭";
    ClipboardSaveFailed => "Couldn't change clipboard translation: settings could not be saved", "无法切换剪贴板翻译：设置保存失败";

    // API keys.
    CredentialStore => "Credential store error: {error}", "凭据存储出错：{error}";
}
