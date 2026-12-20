//! Secrets live only in the OS keychain (Windows Credential Manager, macOS
//! Keychain, Linux keyutils). Everything else stores a [`SecretRef`] and a
//! [`Fingerprint`]. See architecture plan §11.2 and §22.6.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SERVICE: &str = "nasaq";

#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    #[error("no secret stored for `{0}`")]
    Missing(String),
    #[error("keychain error: {0}")]
    Keychain(#[from] keyring::Error),
}

/// A pointer to a secret in the keychain. Safe to persist and log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretRef(pub String);

impl SecretRef {
    pub fn for_connection(name: &str) -> Self {
        Self(format!("provider/{name}"))
    }

    fn entry(&self) -> Result<keyring::Entry, SecretError> {
        Ok(keyring::Entry::new(SERVICE, &self.0)?)
    }

    pub fn store(&self, secret: &str) -> Result<(), SecretError> {
        self.entry()?.set_password(secret)?;
        Ok(())
    }

    pub fn load(&self) -> Result<String, SecretError> {
        match self.entry()?.get_password() {
            Ok(s) => Ok(s),
            Err(keyring::Error::NoEntry) => Err(SecretError::Missing(self.0.clone())),
            Err(e) => Err(e.into()),
        }
    }

    pub fn delete(&self) -> Result<(), SecretError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

/// Display-safe identity of a key: last four characters plus a short hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub last4: String,
    pub sha256_prefix: String,
}

impl Fingerprint {
    pub fn of(secret: &str) -> Self {
        let chars: Vec<char> = secret.chars().collect();
        let last4: String = chars[chars.len().saturating_sub(4)..].iter().collect();
        let digest = Sha256::digest(secret.as_bytes());
        let sha256_prefix = digest[..4].iter().map(|b| format!("{b:02x}")).collect();
        Self { last4, sha256_prefix }
    }
}

impl std::fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "…{} ({})", self.last4, self.sha256_prefix)
    }
}

/// Replace every occurrence of `secret` in `text`, for logs and error messages.
pub fn redact(text: &str, secret: &str) -> String {
    if secret.len() < 8 {
        return text.to_string();
    }
    text.replace(secret, "[REDACTED]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_hides_key() {
        let fp = Fingerprint::of("sk-test-1234567890abcd");
        assert_eq!(fp.last4, "abcd");
        assert_eq!(fp.sha256_prefix.len(), 8);
        assert!(!fp.to_string().contains("1234567890"));
    }

    #[test]
    fn redacts() {
        assert_eq!(redact("auth sk-abcdefgh failed", "sk-abcdefgh"), "auth [REDACTED] failed");
    }
}
