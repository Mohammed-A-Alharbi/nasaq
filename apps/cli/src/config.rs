//! Non-secret user configuration. Keys are never stored here: only a
//! [`SecretRef`] and a [`Fingerprint`].

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use nasaq_secrets::{Fingerprint, SecretRef};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConnection {
    /// User-facing name, unique. Defaults to the manifest id.
    pub name: String,
    pub manifest_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret: Option<SecretRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<Fingerprint>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default)]
    pub providers: Vec<ProviderConnection>,
}

fn schema_version() -> u32 {
    1
}

impl Config {
    pub fn path() -> Result<PathBuf> {
        if let Ok(p) = std::env::var("NASAQ_CONFIG") {
            return Ok(PathBuf::from(p));
        }
        let base = dirs::config_dir().context("no user config directory")?;
        Ok(base.join("nasaq").join("config.json"))
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("reading {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Self { schema_version: 1, ..Default::default() })
            }
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn find(&self, name: &str) -> Option<&ProviderConnection> {
        self.providers.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn find_mut(&mut self, name: &str) -> Option<&mut ProviderConnection> {
        self.providers.iter_mut().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// The named provider, else the default, else the only one configured.
    pub fn resolve(&self, name: Option<&str>) -> Result<&ProviderConnection> {
        if let Some(n) = name {
            return self.find(n).with_context(|| format!("no provider named `{n}`"));
        }
        if let Some(n) = &self.default_provider {
            if let Some(p) = self.find(n) {
                return Ok(p);
            }
        }
        match self.providers.as_slice() {
            [only] => Ok(only),
            [] => bail!("no provider configured yet. Run `nasaq provider add` and paste an API key"),
            _ => bail!("several providers configured; pass --provider or run `nasaq provider default <name>`"),
        }
    }
}
