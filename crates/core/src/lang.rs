use serde::{de, Deserialize, Deserializer, Serialize, Serializer};

struct SourceInfo {
    code: &'static str,
    english_name: &'static str,
    lingua: lingua::Language,
    deepl: &'static str,
    google: &'static str,
}

struct TargetInfo {
    tag: &'static str,
    base: &'static str,
    display: &'static str,
    llm: &'static str,
    deepl: &'static str,
    google: &'static str,
}

static SOURCES: [SourceInfo; 2] = [
    SourceInfo {
        code: "en",
        english_name: "English",
        lingua: lingua::Language::English,
        deepl: "EN",
        google: "en",
    },
    SourceInfo {
        code: "zh",
        english_name: "Chinese",
        lingua: lingua::Language::Chinese,
        deepl: "ZH",
        google: "zh-CN",
    },
];

static TARGETS: [TargetInfo; 4] = [
    TargetInfo {
        tag: "en-US",
        base: "en",
        display: "English (US)",
        llm: "American English",
        deepl: "EN-US",
        google: "en",
    },
    TargetInfo {
        tag: "en-GB",
        base: "en",
        display: "English (UK)",
        llm: "British English",
        deepl: "EN-GB",
        google: "en",
    },
    TargetInfo {
        tag: "zh-Hans",
        base: "zh",
        display: "Chinese (Simplified)",
        llm: "Simplified Chinese",
        deepl: "ZH-HANS",
        google: "zh-CN",
    },
    TargetInfo {
        tag: "zh-Hant",
        base: "zh",
        display: "Chinese (Traditional)",
        llm: "Traditional Chinese",
        deepl: "ZH-HANT",
        google: "zh-TW",
    },
];

static SOURCE_LANGS: [SourceLang; 2] = [SourceLang("en"), SourceLang("zh")];
static TARGET_LANGS: [TargetLang; 4] = [
    TargetLang("en-US"),
    TargetLang("en-GB"),
    TargetLang("zh-Hans"),
    TargetLang("zh-Hant"),
];

/// A supported source (detected) language, identified by its code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceLang(&'static str);

/// A supported translation target, identified by its tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TargetLang(&'static str);

pub fn supported_sources() -> &'static [SourceLang] {
    &SOURCE_LANGS
}

pub fn supported_targets() -> &'static [TargetLang] {
    &TARGET_LANGS
}

impl SourceLang {
    fn info(&self) -> &'static SourceInfo {
        SOURCES.iter().find(|i| i.code == self.0).expect("valid source code")
    }

    pub fn parse(s: &str) -> Option<Self> {
        SOURCES.iter().find(|i| i.code == s).map(|i| Self(i.code))
    }

    pub fn code(&self) -> &'static str {
        self.0
    }

    pub fn english_name(&self) -> &'static str {
        self.info().english_name
    }

    pub fn to_lingua(&self) -> lingua::Language {
        self.info().lingua
    }

    pub fn from_lingua(l: lingua::Language) -> Option<Self> {
        SOURCES.iter().find(|i| i.lingua == l).map(|i| Self(i.code))
    }

    pub fn deepl_code(&self) -> &'static str {
        self.info().deepl
    }

    pub fn google_code(&self) -> &'static str {
        self.info().google
    }
}

impl TargetLang {
    fn info(&self) -> &'static TargetInfo {
        TARGETS.iter().find(|i| i.tag == self.0).expect("valid target tag")
    }

    pub fn parse(s: &str) -> Option<Self> {
        TARGETS.iter().find(|i| i.tag == s).map(|i| Self(i.tag))
    }

    pub fn tag(&self) -> &'static str {
        self.0
    }

    pub fn base(&self) -> SourceLang {
        SourceLang::parse(self.info().base).expect("target base is a source")
    }

    pub fn display_name(&self) -> &'static str {
        self.info().display
    }

    pub fn llm_name(&self) -> &'static str {
        self.info().llm
    }

    pub fn deepl_code(&self) -> &'static str {
        self.info().deepl
    }

    pub fn google_code(&self) -> &'static str {
        self.info().google
    }
}

impl Serialize for SourceLang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for SourceLang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).ok_or_else(|| de::Error::custom(format!("unknown source language: {s}")))
    }
}

impl Serialize for TargetLang {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'de> Deserialize<'de> for TargetLang {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).ok_or_else(|| de::Error::custom(format!("unknown target language: {s}")))
    }
}
