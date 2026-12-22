//! Provider manifests (data, not code), API-key detection, validation and
//! model discovery. See architecture plan §11. The model registry (limits, capabilities, prices)
//! is in [`models`].

pub mod models;

pub use models::{
    Capability, DiscoveredModel, ModelCache, ModelInfo, ModelSpec, Price, PriceOverrides, PriceSource, Tier, cost_usd,
    format_usd, model_info,
};

use std::collections::BTreeMap;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Which wire adapter speaks to this provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterKind {
    OpenaiCompatible,
    Anthropic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthType {
    Bearer,
    XApiKey,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSpec {
    #[serde(rename = "type")]
    pub kind: AuthType,
    #[serde(default)]
    pub key_patterns: Vec<String>,
    #[serde(default)]
    pub env_vars: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndpointSpec {
    #[serde(default = "default_get")]
    pub method: String,
    pub path: String,
}

fn default_get() -> String {
    "GET".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoverySpec {
    pub path: String,
    #[serde(default = "default_id_field")]
    pub id_field: String,
}

fn default_id_field() -> String {
    "id".into()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Quirks {
    /// Send `stream_options.include_usage` and read usage from the final chunk.
    #[serde(default)]
    pub stream_usage: bool,
    /// Request field for the output cap (`max_tokens` or `max_completion_tokens`).
    #[serde(default)]
    pub max_tokens_field: Option<String>,
    /// Send `prompt_cache_key`, the same for every request with the same stable prefix (system
    /// prompt and tools), so the provider routes them to one prompt cache (OpenAI).
    #[serde(default)]
    pub prompt_cache_key: bool,
    /// Mark the stable prefix and the newest message with Anthropic-style `cache_control`
    /// breakpoints (OpenRouter passes them to the models that cache explicitly).
    #[serde(default)]
    pub cache_control: bool,
}

/// How a provider generates images: an OpenAI-style Images API (`data[].b64_json` in the reply).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImagesSpec {
    /// The generation endpoint, relative to the base URL (`/images/generations`, OpenRouter `/images`).
    pub path: String,
    /// A separate endpoint for requests with input images (OpenAI `/images/edits`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edits_path: Option<String>,
    /// Input images go in the generation request as `input_references` (OpenRouter).
    #[serde(default)]
    pub input_references: bool,
    /// A `response_format` value to send (`b64_json` for Gemini); GPT image models reject the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_format: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderManifest {
    pub id: String,
    pub display_name: String,
    pub kind: AdapterKind,
    #[serde(default)]
    pub base_url: Option<String>,
    pub auth: AuthSpec,
    #[serde(default)]
    pub validation: Option<EndpointSpec>,
    #[serde(default)]
    pub discovery: Option<DiscoverySpec>,
    /// Ordered prefixes used to pick a default model from the discovered list.
    #[serde(default)]
    pub default_model_hints: Vec<String>,
    #[serde(default)]
    pub quirks: Quirks,
    #[serde(default)]
    pub docs_url: Option<String>,
    /// Known models: limits, capabilities and prices from the provider's official pages.
    #[serde(default)]
    pub models: Vec<ModelSpec>,
    /// Image generation, when the provider offers it; `None` means it can't make pictures.
    #[serde(default)]
    pub images: Option<ImagesSpec>,
}

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("invalid provider manifest `{file}`: {source}")]
    Manifest { file: &'static str, source: serde_yaml::Error },
    #[error("invalid key pattern in `{provider}`: {source}")]
    Pattern { provider: String, source: regex::Error },
    #[error("unknown provider `{0}`")]
    Unknown(String),
    #[error("provider has no base URL; pass --base-url")]
    NoBaseUrl,
    #[error("the key was rejected (HTTP {status}): {body}")]
    Rejected { status: u16, body: String },
    #[error("network error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("unexpected models response: {0}")]
    BadResponse(String),
    #[error("{0}")]
    Platform(#[from] nasaq_platform::PlatformError),
    #[error("{0}")]
    Storage(#[from] nasaq_storage::StorageError),
}

pub type Result<T> = std::result::Result<T, ProviderError>;

/// Manifests shipped with this build. User/registry manifests come later.
const BUILTIN: &[(&str, &str)] = &[
    ("openrouter.yaml", include_str!("../../../providers/openrouter.yaml")),
    ("anthropic.yaml", include_str!("../../../providers/anthropic.yaml")),
    ("openai.yaml", include_str!("../../../providers/openai.yaml")),
    ("google.yaml", include_str!("../../../providers/google.yaml")),
    ("groq.yaml", include_str!("../../../providers/groq.yaml")),
    ("xai.yaml", include_str!("../../../providers/xai.yaml")),
    ("deepseek.yaml", include_str!("../../../providers/deepseek.yaml")),
    ("mistral.yaml", include_str!("../../../providers/mistral.yaml")),
    ("ollama.yaml", include_str!("../../../providers/ollama.yaml")),
    ("lmstudio.yaml", include_str!("../../../providers/lmstudio.yaml")),
    ("custom.yaml", include_str!("../../../providers/custom.yaml")),
];

struct Entry {
    manifest: ProviderManifest,
    patterns: Vec<Regex>,
}

/// The set of known provider manifests with compiled key patterns.
pub struct Registry {
    entries: Vec<Entry>,
}

impl Registry {
    /// The built-in registry, parsed once.
    pub fn builtin() -> &'static Registry {
        static REG: OnceLock<Registry> = OnceLock::new();
        REG.get_or_init(|| Registry::from_sources(BUILTIN).expect("built-in manifests are valid"))
    }

    pub fn from_sources(sources: &[(&'static str, &str)]) -> Result<Self> {
        let mut entries = Vec::with_capacity(sources.len());
        for (file, text) in sources {
            let manifest: ProviderManifest =
                serde_yaml::from_str(text).map_err(|source| ProviderError::Manifest { file, source })?;
            let patterns = manifest
                .auth
                .key_patterns
                .iter()
                .map(|p| {
                    Regex::new(p).map_err(|source| ProviderError::Pattern { provider: manifest.id.clone(), source })
                })
                .collect::<Result<Vec<_>>>()?;
            entries.push(Entry { manifest, patterns });
        }
        Ok(Self { entries })
    }

    pub fn all(&self) -> impl Iterator<Item = &ProviderManifest> {
        self.entries.iter().map(|e| &e.manifest)
    }

    pub fn get(&self, id: &str) -> Result<&ProviderManifest> {
        self.all().find(|m| m.id.eq_ignore_ascii_case(id)).ok_or_else(|| ProviderError::Unknown(id.to_string()))
    }

    /// Providers whose key pattern matches `key`. More than one means the
    /// caller should show a picker.
    pub fn detect(&self, key: &str) -> Vec<&ProviderManifest> {
        let key = key.trim();
        self.entries.iter().filter(|e| e.patterns.iter().any(|r| r.is_match(key))).map(|e| &e.manifest).collect()
    }

    /// Environment variables that hold a key for some known provider.
    pub fn env_keys(&self) -> Vec<(&ProviderManifest, String)> {
        let mut found = Vec::new();
        for m in self.all() {
            for var in &m.auth.env_vars {
                if std::env::var(var).is_ok_and(|v| !v.trim().is_empty()) {
                    found.push((m, var.clone()));
                    break;
                }
            }
        }
        found
    }
}

/// Everything needed to talk to one configured provider.
#[derive(Debug, Clone)]
pub struct Connection<'a> {
    pub manifest: &'a ProviderManifest,
    pub base_url: String,
    pub api_key: Option<String>,
}

impl<'a> Connection<'a> {
    pub fn new(
        manifest: &'a ProviderManifest,
        base_url_override: Option<&str>,
        api_key: Option<String>,
    ) -> Result<Self> {
        let base_url = base_url_override
            .map(str::to_string)
            .or_else(|| manifest.base_url.clone())
            .ok_or(ProviderError::NoBaseUrl)?
            .trim_end_matches('/')
            .to_string();
        Ok(Self { manifest, base_url, api_key })
    }

    /// Apply the provider's authentication scheme to a request.
    pub fn authorize(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let req = match self.manifest.kind {
            AdapterKind::Anthropic => req.header("anthropic-version", "2023-06-01"),
            AdapterKind::OpenaiCompatible => req,
        };
        match (&self.manifest.auth.kind, &self.api_key) {
            (AuthType::Bearer, Some(k)) => req.bearer_auth(k),
            (AuthType::XApiKey, Some(k)) => req.header("x-api-key", k),
            _ => req,
        }
    }

    /// A cheap authenticated call that confirms the key works.
    pub async fn validate(&self, http: &reqwest::Client) -> Result<()> {
        let path = self.manifest.validation.as_ref().map(|v| v.path.as_str()).unwrap_or("/models");
        let resp = self.authorize(http.get(format!("{}{}", self.base_url, path))).send().await?;
        check(resp).await.map(|_| ())
    }

    /// List the model IDs this key can use.
    pub async fn discover_models(&self, http: &reqwest::Client) -> Result<Vec<String>> {
        Ok(self.discover(http).await?.into_iter().map(|m| m.id).collect())
    }

    /// List the models this key can use, with the metadata the provider sends.
    pub async fn discover(&self, http: &reqwest::Client) -> Result<Vec<DiscoveredModel>> {
        let (path, id_field) = match &self.manifest.discovery {
            Some(d) => (d.path.as_str(), d.id_field.as_str()),
            None => ("/models", "id"),
        };
        let mut url = format!("{}{}", self.base_url, path);
        if self.manifest.kind == AdapterKind::Anthropic {
            url.push_str("?limit=1000");
        }
        let resp = self.authorize(http.get(url)).send().await?;
        let body: serde_json::Value = check(resp).await?.json().await?;
        models::parse_models(&body, id_field)
    }

    /// [`Connection::discover`] through the cache file at `cache`: a list younger than a day is
    /// used as it is, unless `refresh`. When fetching fails, an older list is better than none.
    pub async fn discover_cached(
        &self,
        http: &reqwest::Client,
        cache: &std::path::Path,
        refresh: bool,
    ) -> Result<Vec<DiscoveredModel>> {
        let now = nasaq_storage::now_ms();
        let old = ModelCache::load(cache).filter(|c| c.base_url == self.base_url);
        if !refresh && let Some(c) = old.as_ref().filter(|c| c.is_fresh(now, &self.base_url)) {
            return Ok(c.models.clone());
        }
        match self.discover(http).await {
            Ok(models) => {
                let fresh = ModelCache {
                    schema_version: ModelCache::SCHEMA_VERSION,
                    fetched_at_ms: now,
                    provider: self.manifest.id.clone(),
                    base_url: self.base_url.clone(),
                    models,
                };
                // A cache that can't be written only costs a fetch next time.
                let _ = fresh.save(cache);
                Ok(fresh.models)
            }
            Err(e) => old.map(|c| c.models).ok_or(e),
        }
    }
}

/// Pick a default model: the first discovered model matching the manifest's
/// ordered hints, else the first chat-looking model.
pub fn pick_default_model(manifest: &ProviderManifest, models: &[String]) -> Option<String> {
    for hint in &manifest.default_model_hints {
        // Prefer the newest-looking ID among matches (IDs sort roughly by version).
        if let Some(m) = models.iter().filter(|m| m.starts_with(hint.as_str())).max() {
            return Some(m.clone());
        }
    }
    const NOT_CHAT: [&str; 6] = ["embed", "whisper", "tts", "dall-e", "moderation", "image"];
    models.iter().find(|m| !NOT_CHAT.iter().any(|bad| m.contains(bad))).cloned()
}

async fn check(resp: reqwest::Response) -> Result<reqwest::Response> {
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let body = resp.text().await.unwrap_or_default();
    Err(ProviderError::Rejected { status: status.as_u16(), body: truncate(&body, 300) })
}

pub(crate) fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

/// Summary of all manifests, keyed by id (for `nasaq provider catalog`).
pub fn catalog() -> BTreeMap<String, String> {
    Registry::builtin().all().map(|m| (m.id.clone(), m.display_name.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(found: Vec<&ProviderManifest>) -> Vec<&str> {
        found.iter().map(|m| m.id.as_str()).collect()
    }

    #[test]
    fn builtin_manifests_parse() {
        assert!(Registry::builtin().all().count() >= 10);
    }

    #[test]
    fn image_apis_come_from_the_manifests() {
        let r = Registry::builtin();
        let openai = r.get("openai").unwrap().images.as_ref().unwrap();
        assert_eq!(openai.path, "/images/generations");
        assert_eq!(openai.edits_path.as_deref(), Some("/images/edits"));
        assert!(r.get("openrouter").unwrap().images.as_ref().unwrap().input_references);
        let google = r.get("google").unwrap().images.as_ref().unwrap();
        assert_eq!(google.response_format.as_deref(), Some("b64_json"));
        assert!(r.get("anthropic").unwrap().images.is_none());
    }

    #[test]
    fn detects_keys_by_prefix() {
        let r = Registry::builtin();
        let or = format!("sk-or-v1-{}", "a".repeat(64));
        assert_eq!(ids(r.detect(&or)), ["openrouter"]);
        assert_eq!(ids(r.detect("sk-ant-api03-abcdefghijklmnopqrstuvwxyz")), ["anthropic"]);
        assert_eq!(ids(r.detect("sk-proj-abcdefghijklmnopqrstuvwxyz012345")), ["openai"]);
        assert_eq!(ids(r.detect(&format!("AIza{}", "B".repeat(35)))), ["google"]);
        assert_eq!(ids(r.detect("gsk_abcdefghijklmnopqrstuvwxyz")), ["groq"]);
        assert_eq!(ids(r.detect("xai-abcdefghijklmnopqrstuvwxyz")), ["xai"]);
        assert!(r.detect("hello").is_empty());
    }

    #[test]
    fn hex_sk_key_is_ambiguous() {
        let found = Registry::builtin().detect(&format!("sk-{}", "ab12".repeat(8)));
        let mut found = ids(found);
        found.sort();
        assert_eq!(found, ["deepseek", "openai"]);
    }

    #[test]
    fn picks_default_from_hints() {
        let m = Registry::builtin().get("anthropic").unwrap();
        let models =
            vec!["claude-haiku-4-5".to_string(), "claude-sonnet-4-5".to_string(), "claude-sonnet-4".to_string()];
        assert_eq!(pick_default_model(m, &models).as_deref(), Some("claude-sonnet-4-5"));
    }

    #[test]
    fn default_skips_embedding_models() {
        let m = Registry::builtin().get("custom").unwrap();
        let models = vec!["text-embed-3".to_string(), "my-chat".to_string()];
        assert_eq!(pick_default_model(m, &models).as_deref(), Some("my-chat"));
    }
}
