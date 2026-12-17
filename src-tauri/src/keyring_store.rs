//! API keys in the OS credential store (service `translator-app`, user = engine id).

use std::path::Path;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error};
use translator_core::i18n::Msg;
use translator_core::SecretStore;

pub const SERVICE: &str = "translator-app";

type Flush = Box<dyn Fn() -> keyring_core::Result<()> + Send + Sync>;

pub struct KeyringSecrets {
    store: Arc<CredentialStore>,
    /// Persists stores that do not save on every change (the dev-only sample store).
    flush: Option<Flush>,
}

impl KeyringSecrets {
    pub fn new(store: Arc<CredentialStore>) -> Self {
        Self { store, flush: None }
    }

    fn entry(&self, id: &str) -> Result<Entry, String> {
        Entry::new_in_store(&self.store, SERVICE, id).map_err(describe)
    }

    fn flush(&self) -> Result<(), String> {
        self.flush
            .as_ref()
            .map_or(Ok(()), |f| f().map_err(describe))
    }
}

/// Error text for the UI; keyring errors' `Display` never includes the secret.
fn describe(e: Error) -> String {
    Msg::CredentialStore.fill(&[("error", &e.to_string())])
}

impl SecretStore for KeyringSecrets {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        match self.entry(id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(describe(e)),
        }
    }

    fn set(&self, id: &str, secret: &str) -> Result<(), String> {
        self.entry(id)?.set_password(secret).map_err(describe)?;
        self.flush()
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        match self.entry(id)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => self.flush(),
            Err(e) => Err(describe(e)),
        }
    }
}

/// Windows Credential Manager, also installed as the `keyring_core` default store.
#[cfg(windows)]
pub fn platform_secrets(_config_dir: &Path) -> Result<KeyringSecrets, String> {
    let store: Arc<CredentialStore> =
        windows_native_keyring_store::Store::new().map_err(describe)?;
    keyring_core::set_default_store(store.clone());
    Ok(KeyringSecrets::new(store))
}

/// Dev builds on other platforms: the `keyring_core` sample store, saved in a file
/// in the config dir. Not secure.
#[cfg(not(windows))]
pub fn platform_secrets(config_dir: &Path) -> Result<KeyringSecrets, String> {
    use keyring_core::sample;
    let io = |e: std::io::Error| Msg::CredentialStore.fill(&[("error", &e.to_string())]);
    std::fs::create_dir_all(config_dir).map_err(io)?;
    let path = config_dir.join("dev-keys.ron");
    let path = path
        .to_str()
        .ok_or_else(|| Msg::CredentialStore.fill(&[("error", "config path is not UTF-8")]))?;
    eprintln!("warning: API keys are kept in {path}, which is NOT secure (dev build)");
    let sample = sample::Store::new_with_backing(path).map_err(describe)?;
    let store: Arc<CredentialStore> = sample.clone();
    keyring_core::set_default_store(store.clone());
    Ok(KeyringSecrets {
        store,
        flush: Some(Box::new(move || sample.save())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secrets() -> KeyringSecrets {
        KeyringSecrets::new(keyring_core::mock::Store::new().unwrap())
    }

    #[test]
    fn roundtrip() {
        let s = secrets();
        s.set("openai:abc", "sk-123").unwrap();
        assert_eq!(s.get("openai:abc").unwrap(), Some("sk-123".to_string()));
        s.set("openai:abc", "sk-456").unwrap();
        assert_eq!(s.get("openai:abc").unwrap(), Some("sk-456".to_string()));
    }

    #[test]
    fn unknown_id_is_none() {
        assert_eq!(secrets().get("claude").unwrap(), None);
    }

    #[test]
    fn delete_then_get_is_none() {
        let s = secrets();
        s.set("deepl", "k:fx").unwrap();
        s.delete("deepl").unwrap();
        assert_eq!(s.get("deepl").unwrap(), None);
    }

    #[test]
    fn deleting_a_missing_key_is_ok() {
        secrets().delete("google").unwrap();
    }
}
