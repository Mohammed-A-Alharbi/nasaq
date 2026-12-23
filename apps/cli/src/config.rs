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
    /// Folders the user said they trust (the session asks once per folder).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trusted_folders: Vec<String>,
    /// Which model each role uses: `roles`, `routes` and `pool` (pipeline.md §15.1).
    #[serde(flatten)]
    pub bindings: nasaq_roles::Bindings,
    /// Your own model prices (USD per million tokens), keyed `"<provider>:<model>"`; they win over
    /// the provider's and the manifest's. `<provider>` is a connection name or provider ID.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub prices: nasaq_providers::PriceOverrides,
    /// Connections (Wasla) by id: plain values here, secret ones in the keychain.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub connections: std::collections::BTreeMap<String, crate::capabilities::ConnectionValues>,
    /// Your AI cost cap per request (USD) for every project; a project's `[budget]` or a request's
    /// own budget wins. With a cap, policy approves G2 when the priced estimate fits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_cap_usd: Option<f64>,
    /// Capability settings for every project: privacy, pinned methods, a model per capability.
    #[serde(default, skip_serializing_if = "crate::capabilities::CapabilitySettings::is_empty")]
    pub capabilities: crate::capabilities::CapabilitySettings,
    /// OS notifications when a run needs you, for every project: `on` (unset), `off`, or kinds
    /// separated by commas (ADR 0028); a project's `[defaults] notify` wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<String>,
    /// Interface sounds (brand/sounds/), for every project: `on` (unset) or `off`; a project's
    /// `[defaults] sound` wins, and `NASAQ_SOUND=off` turns them off for one process.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
}

fn schema_version() -> u32 {
    1
}

/// One of the user's default files for every project, beside `config.json`: `NASAQ.md`
/// (instructions) or `policy.toml` (permission rules).
pub fn defaults_file(name: &str) -> Result<PathBuf> {
    let cfg = Config::path()?;
    Ok(cfg.parent().map(std::path::Path::to_path_buf).unwrap_or_default().join(name))
}

impl Config {
    pub fn path() -> Result<PathBuf> {
        Ok(nasaq_platform::paths::config_file()?)
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).with_context(|| format!("reading {}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self { schema_version: 1, ..Default::default() }),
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

    /// Whether `dir` or a folder above it was trusted.
    pub fn is_trusted(&self, dir: &std::path::Path) -> bool {
        self.trusted_folders.iter().any(|t| dir.starts_with(t))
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
        if let Some(p) = self.default_provider.as_deref().and_then(|n| self.find(n)) {
            return Ok(p);
        }
        match self.providers.as_slice() {
            [only] => Ok(only),
            [] => bail!("no provider configured yet. Run `nasaq provider add` and paste an API key"),
            _ => bail!("several providers configured; pass --provider or run `nasaq provider default <name>`"),
        }
    }
}
