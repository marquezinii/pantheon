//! API keys live in the OS credential store (Windows Credential Manager,
//! macOS Keychain, Secret Service on Linux), never in the config file.

use anyhow::{Context, Result};

use crate::config::ProviderConfig;

const SERVICE: &str = "Omnigent";

fn entry(provider_id: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("provider:{provider_id}")).context("abrindo o cofre de credenciais")
}

/// The key stored for this provider, or the one in its environment variable.
pub fn api_key(provider: &ProviderConfig) -> Option<String> {
    if let Ok(entry) = entry(&provider.id)
        && let Ok(key) = entry.get_password()
        && !key.trim().is_empty()
    {
        return Some(key);
    }
    let env = provider.api_key_env.trim();
    if env.is_empty() {
        return None;
    }
    std::env::var(env).ok().filter(|k| !k.trim().is_empty())
}

pub fn has_stored_key(provider_id: &str) -> bool {
    entry(provider_id).and_then(|e| Ok(e.get_password()?)).map(|k| !k.is_empty()).unwrap_or(false)
}

pub fn store_api_key(provider_id: &str, key: &str) -> Result<()> {
    entry(provider_id)?.set_password(key.trim()).context("salvando a chave no cofre de credenciais")
}

pub fn delete_api_key(provider_id: &str) -> Result<()> {
    match entry(provider_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(err) => Err(err).context("apagando a chave do cofre de credenciais"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real OS credential store: run with `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn keyring_roundtrip() {
        let id = format!("omnigent-test-{}", uuid::Uuid::new_v4());
        let provider = ProviderConfig {
            id: id.clone(),
            name: "teste".into(),
            kind: crate::config::ProviderKind::OpenAiCompatible,
            base_url: String::new(),
            api_key_env: String::new(),
            models: vec![],
            command: String::new(),
            enabled: true,
            needs_key: true,
            notes: String::new(),
        };
        assert_eq!(api_key(&provider), None);
        store_api_key(&id, "  sk-test-123  ").unwrap();
        assert!(has_stored_key(&id));
        assert_eq!(api_key(&provider).as_deref(), Some("sk-test-123"));
        delete_api_key(&id).unwrap();
        assert!(!has_stored_key(&id));
        delete_api_key(&id).unwrap();
    }
}
