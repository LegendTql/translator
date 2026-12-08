pub mod detect;
pub mod lang;
pub mod md;
pub mod protect;
pub mod resolve;
pub mod settings;

pub use lang::{supported_sources, supported_targets, SourceLang, TargetLang};
pub use settings::{load as load_settings, save as save_settings, OpenAiProfile, Rule, Settings, SettingsError};
pub use resolve::{resolve_target, SourceChoice};
pub use detect::{Detection, Detector};
