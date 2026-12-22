//! Model registry: what a model can take (context, output cap, capabilities) and what it costs.
//!
//! Three sources, in order of precedence for the price:
//! 1. **override**: the user's own `prices` in the global config (local and custom models);
//! 2. **provider**: metadata the provider's `/models` endpoint returned (OpenRouter sends prices;
//!    Anthropic sends limits and image support), cached on disk for a day;
//! 3. **manifest**: the `models:` list in `providers/<id>.yaml`, filled from the provider's
//!    official pages with the page and the date it was checked.
//!
//! Limits come from the provider when it sends them, else from the manifest; capabilities from both.
//! An unknown price stays unknown: [`ModelInfo::price`] is `None`, never a guess.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nasaq_domain::Usage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{ProviderError, ProviderManifest, Registry, Result};

/// What a model accepts or produces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Text in, text out.
    Text,
    /// Accepts images.
    Vision,
    /// Produces embeddings.
    Embed,
    /// Calls tools (function calling).
    Tools,
    /// Generates images: the model outputs pictures (see `ProviderManifest::images` for the API).
    Image,
}

impl Capability {
    /// The lower-case name used in manifests and output.
    pub fn name(self) -> &'static str {
        match self {
            Capability::Text => "text",
            Capability::Vision => "vision",
            Capability::Embed => "embed",
            Capability::Tools => "tools",
            Capability::Image => "image",
        }
    }
}

/// How strong a model is for agent work, as a provider manifest records it. Routes are filled
/// from it when the user hasn't set them (`nasaq-roles` auto routes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Cheap and quick: simple, well-specified work.
    Fast,
    /// The everyday model.
    Balanced,
    /// The strongest model worth its price for hard work.
    Smart,
    /// Stronger still, at a price well above `smart`.
    Frontier,
}

impl Tier {
    /// The lower-case name used in manifests and output.
    pub fn name(self) -> &'static str {
        match self {
            Tier::Fast => "fast",
            Tier::Balanced => "balanced",
            Tier::Smart => "smart",
            Tier::Frontier => "frontier",
        }
    }
}

/// Prices in USD per million tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Price {
    /// Input tokens that weren't read from a prompt cache.
    pub input: f64,
    /// Output tokens (including reasoning tokens).
    pub output: f64,
    /// Input tokens read from a prompt cache; billed as `input` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input: Option<f64>,
    /// Input tokens written to a prompt cache; billed as `input` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_input: Option<f64>,
    /// Higher prices for calls whose prompt is longer than a threshold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_context: Option<LongContextPrice>,
}

/// Prices that apply instead of the base ones when a call's prompt has more than
/// `above_input_tokens` input tokens (cached ones included).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LongContextPrice {
    /// The threshold: a prompt with more input tokens than this pays these prices.
    pub above_input_tokens: u64,
    /// USD per million uncached input tokens.
    pub input: f64,
    /// USD per million output tokens.
    pub output: f64,
    /// USD per million cached input tokens; billed as `input` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input: Option<f64>,
    /// USD per million input tokens written to a prompt cache; billed as `input` when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_input: Option<f64>,
}

/// One `models:` entry of a provider manifest.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelSpec {
    /// A model ID, or a pattern where `*` matches any run of characters (`claude-haiku-4-5*`).
    pub id: String,
    /// Context window in tokens (input plus output).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    /// The largest output a single call may ask for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    /// What the model can do; empty means not recorded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<Capability>,
    /// The price, when an official page states it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<Price>,
    /// The page the price was read from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_source: Option<String>,
    /// The date (YYYY-MM-DD) the price was last checked against that page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_checked: Option<String>,
    /// `false` for models that refuse a forced tool call (`tool_choice` naming a tool), such as
    /// Claude Opus 5.5: structured output then asks with `auto` and checks that the call came
    /// (ADR 0019). Unset means forcing works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forced_tool_choice: Option<bool>,
    /// How strong the model is for agent work; unset means NASAQ judges it by price or size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
}

/// Metadata a provider's `/models` endpoint returned for one model.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DiscoveredModel {
    /// The model ID to send in requests.
    pub id: String,
    /// Context window in tokens, if the provider said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_tokens: Option<u64>,
    /// Output cap per call, if the provider said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    /// Capabilities the provider reported; empty means not reported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<Capability>,
    /// The price, if the provider sent one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<Price>,
}

/// Where a model's price came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceSource {
    /// The user's `prices` in the global config.
    Override,
    /// The provider's `/models` endpoint.
    Provider,
    /// The provider manifest shipped with NASAQ.
    Manifest,
}

impl PriceSource {
    /// The lower-case name used in events and output.
    pub fn name(self) -> &'static str {
        match self {
            PriceSource::Override => "override",
            PriceSource::Provider => "provider",
            PriceSource::Manifest => "manifest",
        }
    }
}

/// Everything known about one model of one provider.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// The model ID.
    pub id: String,
    /// Context window in tokens.
    pub context_tokens: Option<u64>,
    /// Output cap per call.
    pub max_output_tokens: Option<u64>,
    /// What the model can do; empty means unknown.
    pub capabilities: Vec<Capability>,
    /// USD per million tokens; `None` when no source states it.
    pub price: Option<Price>,
    /// Where `price` came from.
    pub price_source: Option<PriceSource>,
    /// For a manifest price: the page it was read from.
    pub price_url: Option<String>,
    /// For a manifest price: when it was checked.
    pub price_checked: Option<String>,
    /// The manifest's tier for this model, if it records one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
    /// The model's position in its manifest (newest first), if it is listed there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_rank: Option<usize>,
}

impl ModelInfo {
    /// The cost of one call, or `None` when the price is unknown.
    pub fn cost(&self, usage: &Usage) -> Option<f64> {
        self.price.as_ref().map(|p| cost_usd(usage, p))
    }
}

/// User price overrides, keyed `"<provider>:<model>"`; the model part may use `*` patterns.
pub type PriceOverrides = BTreeMap<String, Price>;

/// The cost in USD of one call with `usage` at `price`.
///
/// `usage.input_tokens` counts every input token, cached ones included (both adapters report it
/// that way), so cached and cache-written tokens are taken out of it and billed at their own rates,
/// never twice.
/// The long-context prices apply when the call's prompt is over their threshold.
pub fn cost_usd(usage: &Usage, price: &Price) -> f64 {
    let (input, output, cached, write) = match &price.long_context {
        Some(l) if usage.input_tokens > l.above_input_tokens => {
            (l.input, l.output, l.cached_input, l.cache_write_input)
        }
        _ => (price.input, price.output, price.cached_input, price.cache_write_input),
    };
    let cached_tokens = usage.cached_input_tokens.min(usage.input_tokens);
    let written = usage.cache_write_input_tokens.min(usage.input_tokens - cached_tokens);
    let fresh = usage.input_tokens - cached_tokens - written;
    let micro = fresh as f64 * input
        + cached_tokens as f64 * cached.unwrap_or(input)
        + written as f64 * write.unwrap_or(input)
        + usage.output_tokens as f64 * output;
    micro / 1_000_000.0
}

/// Format a cost for people: `$0.0123`, or `$?` when unknown.
pub fn format_usd(cost: Option<f64>) -> String {
    match cost {
        Some(c) => format!("${c:.4}"),
        None => "$?".to_string(),
    }
}

/// Whether `text` matches `pattern`, where `*` matches any run of characters (ASCII case ignored).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p = pattern.to_ascii_lowercase();
    let t = text.to_ascii_lowercase();
    let parts: Vec<&str> = p.split('*').collect();
    if parts.len() == 1 {
        return p == t;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !t.starts_with(first) || t.len() < first.len() + last.len() || !t.ends_with(last) {
        return false;
    }
    let mut rest = &t[first.len()..t.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// The entry that best matches `model` among `(pattern, value)` pairs: an exact ID first, then
/// the pattern with the most literal characters. A leading `models/` (Gemini) is ignored.
fn best_match<'a, T>(items: impl Iterator<Item = (&'a str, T)>, model: &str) -> Option<T> {
    let bare = model.strip_prefix("models/").unwrap_or(model);
    let mut best: Option<(usize, T)> = None;
    for (pattern, value) in items {
        let pat = pattern.strip_prefix("models/").unwrap_or(pattern);
        if !glob_match(pat, bare) {
            continue;
        }
        let score = if pat.contains('*') { pat.len() - pat.matches('*').count() } else { usize::MAX };
        if best.as_ref().is_none_or(|(s, _)| score > *s) {
            best = Some((score, value));
        }
    }
    best.map(|(_, v)| v)
}

impl ProviderManifest {
    /// The manifest's entry for `model`: an exact ID first, then the most specific pattern.
    pub fn model_spec(&self, model: &str) -> Option<&ModelSpec> {
        best_match(self.models.iter().map(|m| (m.id.as_str(), m)), model)
    }

    /// Whether `model` accepts a forced tool call (true unless its entry says otherwise).
    pub fn forced_tool_choice(&self, model: &str) -> bool {
        self.model_spec(model).and_then(|m| m.forced_tool_choice).unwrap_or(true)
    }
}

/// The override for `provider` and `model`, if the user set one.
pub fn price_override<'a>(overrides: &'a PriceOverrides, provider: &str, model: &str) -> Option<&'a Price> {
    let items = overrides.iter().filter_map(|(key, price)| {
        let (p, m) = key.split_once(':')?;
        p.eq_ignore_ascii_case(provider).then_some((m, price))
    });
    best_match(items, model)
}

/// What is known about `model` on the provider whose manifest ID is `provider_id`.
///
/// Price precedence: `overrides` (`"<provider_id>:<model>"`), then `discovered`, then the manifest.
/// Limits: `discovered` when it has them, else the manifest. Capabilities: both together.
pub fn model_info(
    provider_id: &str,
    model: &str,
    discovered: Option<&DiscoveredModel>,
    overrides: &PriceOverrides,
) -> ModelInfo {
    let manifest = Registry::builtin().get(provider_id).ok();
    model_info_in(manifest, provider_id, model, discovered, overrides)
}

/// [`model_info`] with the manifest given (or none, for a provider NASAQ doesn't ship).
pub fn model_info_in(
    manifest: Option<&ProviderManifest>,
    provider_id: &str,
    model: &str,
    discovered: Option<&DiscoveredModel>,
    overrides: &PriceOverrides,
) -> ModelInfo {
    let spec = manifest.and_then(|m| m.model_spec(model));
    let mut info = ModelInfo {
        id: model.to_string(),
        context_tokens: discovered.and_then(|d| d.context_tokens).or(spec.and_then(|s| s.context_tokens)),
        max_output_tokens: discovered.and_then(|d| d.max_output_tokens).or(spec.and_then(|s| s.max_output_tokens)),
        tier: spec.and_then(|s| s.tier),
        manifest_rank: spec.and_then(|s| manifest?.models.iter().position(|m| std::ptr::eq(m, s))),
        ..Default::default()
    };
    // Both lists: providers report only some capabilities (Anthropic's API doesn't list tools).
    info.capabilities = discovered.map(|d| d.capabilities.clone()).unwrap_or_default();
    info.capabilities.extend(spec.map(|s| s.capabilities.iter().copied()).into_iter().flatten());
    info.capabilities.sort();
    info.capabilities.dedup();
    if let Some(p) = price_override(overrides, provider_id, model) {
        info.price = Some(p.clone());
        info.price_source = Some(PriceSource::Override);
    } else if let Some(p) = discovered.and_then(|d| d.price.clone()) {
        info.price = Some(p);
        info.price_source = Some(PriceSource::Provider);
    } else if let Some(s) = spec.filter(|s| s.price.is_some()) {
        info.price = s.price.clone();
        info.price_source = Some(PriceSource::Manifest);
        info.price_url = s.price_source.clone();
        info.price_checked = s.price_checked.clone();
    }
    info
}

/// Read every model in a `/models` response, with whatever metadata it carries.
///
/// Understands OpenRouter's shape (`context_length`, `top_provider.max_completion_tokens`,
/// `architecture.input_modalities`/`output_modalities` (`image` output = [`Capability::Image`]),
/// `supported_parameters`, `pricing.prompt`/`completion`/
/// `input_cache_read` / `input_cache_write` in USD per token as strings; `-1` means no fixed price) and Anthropic's
/// (`max_input_tokens`, `max_tokens`, `capabilities.image_input`). Other lists give IDs only.
pub fn parse_models(body: &Value, id_field: &str) -> Result<Vec<DiscoveredModel>> {
    let list = body
        .get("data")
        .or_else(|| body.get("models"))
        .and_then(|v| v.as_array())
        .ok_or_else(|| ProviderError::BadResponse(crate::truncate(&body.to_string(), 200)))?;
    let mut out: Vec<DiscoveredModel> = list
        .iter()
        .filter_map(|m| {
            let id = m.get(id_field)?.as_str()?.to_string();
            Some(DiscoveredModel {
                id,
                context_tokens: positive(&m["context_length"])
                    .or_else(|| positive(&m["max_input_tokens"]))
                    .or_else(|| positive(&m["top_provider"]["context_length"])),
                max_output_tokens: positive(&m["top_provider"]["max_completion_tokens"])
                    .or_else(|| positive(&m["max_tokens"])),
                capabilities: capabilities(m),
                price: openrouter_price(&m["pricing"]),
            })
        })
        .collect();
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out.dedup_by(|a, b| a.id == b.id);
    Ok(out)
}

fn positive(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n > 0)
}

fn capabilities(m: &Value) -> Vec<Capability> {
    let mut caps = Vec::new();
    let has = |v: &Value, want: &str| v.as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(want)));
    let arch = &m["architecture"];
    if arch.is_object() {
        if has(&arch["input_modalities"], "text") && has(&arch["output_modalities"], "text") {
            caps.push(Capability::Text);
        }
        if has(&arch["input_modalities"], "image") {
            caps.push(Capability::Vision);
        }
        if has(&arch["output_modalities"], "embeddings") {
            caps.push(Capability::Embed);
        }
        if has(&arch["output_modalities"], "image") {
            caps.push(Capability::Image);
        }
    }
    let anthropic = &m["capabilities"];
    if anthropic.is_object() {
        caps.push(Capability::Text);
        if anthropic["image_input"]["supported"].as_bool() == Some(true) {
            caps.push(Capability::Vision);
        }
    }
    if has(&m["supported_parameters"], "tools") {
        caps.push(Capability::Tools);
    }
    caps.sort();
    caps.dedup();
    caps
}

/// USD per token as a string (OpenRouter) → USD per million tokens. Negative means no fixed price.
fn per_million(v: &Value) -> Option<f64> {
    let per_token: f64 = match v {
        Value::String(s) => s.trim().parse().ok()?,
        Value::Number(n) => n.as_f64()?,
        _ => return None,
    };
    if !per_token.is_finite() || per_token < 0.0 {
        return None;
    }
    // Round away float noise (0.000003 * 1e6 = 3.0000000000000004).
    Some((per_token * 1e6 * 1e9).round() / 1e9)
}

fn openrouter_price(p: &Value) -> Option<Price> {
    Some(Price {
        input: per_million(&p["prompt"])?,
        output: per_million(&p["completion"])?,
        cached_input: per_million(&p["input_cache_read"]),
        cache_write_input: per_million(&p["input_cache_write"]),
        long_context: None,
    })
}

/// How long discovered metadata is used before it is fetched again.
pub const CACHE_MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;

/// Discovered models of one connection, saved so a run doesn't fetch `/models` every time.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCache {
    /// Format version of this file.
    pub schema_version: u32,
    /// When the list was fetched (milliseconds since the Unix epoch).
    pub fetched_at_ms: i64,
    /// The manifest ID of the provider.
    pub provider: String,
    /// The base URL the list came from; a different URL means a different list.
    pub base_url: String,
    /// The models, sorted by ID.
    pub models: Vec<DiscoveredModel>,
}

impl ModelCache {
    /// Current version of the cache file format.
    pub const SCHEMA_VERSION: u32 = 1;

    /// The cache file for the connection named `connection`, under the data folder.
    pub fn path_for(connection: &str) -> Result<PathBuf> {
        let safe: String = connection
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        Ok(nasaq_platform::paths::data_dir()?.join("cache").join("models").join(format!("{safe}.json")))
    }

    /// Read a cache file; `None` when it is missing, unreadable or from another format version.
    pub fn load(path: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(path).ok()?;
        let cache: Self = serde_json::from_str(&text).ok()?;
        (cache.schema_version == Self::SCHEMA_VERSION).then_some(cache)
    }

    /// Write the cache file atomically.
    pub fn save(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(|e| ProviderError::BadResponse(e.to_string()))?;
        nasaq_storage::write_atomic(path, &bytes)?;
        Ok(())
    }

    /// Whether the list is younger than [`CACHE_MAX_AGE_MS`] at `now_ms` and came from `base_url`.
    pub fn is_fresh(&self, now_ms: i64, base_url: &str) -> bool {
        self.base_url == base_url && (0..CACHE_MAX_AGE_MS).contains(&(now_ms - self.fetched_at_ms))
    }

    /// The entry for `model`, if the list has it.
    pub fn get(&self, model: &str) -> Option<&DiscoveredModel> {
        self.models.iter().find(|m| m.id == model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn price(input: f64, output: f64, cached: Option<f64>) -> Price {
        Price { input, output, cached_input: cached, cache_write_input: None, long_context: None }
    }

    fn usage(input: u64, cached: u64, output: u64) -> Usage {
        Usage { input_tokens: input, output_tokens: output, cached_input_tokens: cached, ..Usage::default() }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn glob_matching() {
        assert!(glob_match("claude-haiku-4-5*", "claude-haiku-4-5-20251001"));
        assert!(glob_match("claude-haiku-4-5*", "claude-haiku-4-5"));
        assert!(glob_match("*", "anything"));
        assert!(glob_match("a*c*e", "abcde"));
        assert!(glob_match("GPT-6*", "gpt-6-luna"));
        assert!(!glob_match("claude-haiku-4-5*", "claude-haiku-4-6"));
        assert!(!glob_match("a*b*a", "ab"));
        assert!(!glob_match("exact", "exactly"));
    }

    #[test]
    fn exact_id_beats_patterns_and_longer_pattern_wins() {
        let specs = [("claude-*", 1), ("claude-opus-*", 2), ("claude-opus-5", 3)];
        let pick = |m: &str| best_match(specs.iter().map(|(p, v)| (*p, *v)), m);
        assert_eq!(pick("claude-opus-5"), Some(3));
        assert_eq!(pick("claude-opus-5-5"), Some(2));
        assert_eq!(pick("claude-sonnet-5"), Some(1));
        assert_eq!(pick("gpt-6"), None);
        let gemini = [("gemini-3-flash-preview", 1)];
        assert_eq!(best_match(gemini.iter().map(|(p, v)| (*p, *v)), "models/gemini-3-flash-preview"), Some(1));
    }

    #[test]
    fn cost_bills_cached_tokens_once() {
        // 1,000 input of which 400 cached, 100 output, at $4 / $0.20 cached / $20.
        let p = price(4.0, 20.0, Some(0.2));
        let c = cost_usd(&usage(1000, 400, 100), &p);
        assert!(close(c, (600.0 * 4.0 + 400.0 * 0.2 + 100.0 * 20.0) / 1e6), "{c}");
        // Without a cached price, cached tokens pay the input price (and still once).
        let c = cost_usd(&usage(1000, 400, 0), &price(4.0, 20.0, None));
        assert!(close(c, 1000.0 * 4.0 / 1e6));
        // A cached count larger than the input (a bad report) is capped.
        let c = cost_usd(&usage(10, 50, 0), &p);
        assert!(close(c, 10.0 * 0.2 / 1e6));
    }

    #[test]
    fn long_context_prices_apply_above_the_threshold() {
        let mut p = price(0.10, 0.50, Some(0.01));
        p.long_context = Some(LongContextPrice {
            above_input_tokens: 100_000,
            input: 0.50,
            output: 2.50,
            cached_input: Some(0.05),
            cache_write_input: None,
        });
        assert!(close(cost_usd(&usage(100_000, 0, 0), &p), 100_000.0 * 0.10 / 1e6));
        assert!(close(cost_usd(&usage(100_001, 1, 1000), &p), (100_000.0 * 0.5 + 0.05 + 1000.0 * 2.5) / 1e6));
    }

    #[test]
    fn cache_writes_are_billed_at_their_own_rate_once() {
        let mut p = price(0.10, 0.50, Some(0.01));
        p.cache_write_input = Some(0.125);
        // 10k prompt: 6k read from the cache, 3k written to it, 1k fresh.
        let u = Usage {
            input_tokens: 10_000,
            output_tokens: 0,
            cached_input_tokens: 6_000,
            cache_write_input_tokens: 3_000,
            cache_reported: true,
        };
        assert!(close(cost_usd(&u, &p), (1_000.0 * 0.10 + 6_000.0 * 0.01 + 3_000.0 * 0.125) / 1e6));
        p.cache_write_input = None;
        assert!(close(cost_usd(&u, &p), (4_000.0 * 0.10 + 6_000.0 * 0.01) / 1e6), "writes cost input when unpriced");
    }

    #[test]
    fn unknown_price_gives_no_cost() {
        let info = model_info("ollama", "llama3", None, &PriceOverrides::new());
        assert_eq!(info.price, None);
        assert_eq!(info.price_source, None);
        assert_eq!(info.cost(&usage(10, 0, 10)), None);
        assert_eq!(format_usd(info.cost(&usage(10, 0, 10))), "$?");
        assert_eq!(format_usd(Some(0.012345)), "$0.0123");
    }

    #[test]
    fn price_precedence_override_then_provider_then_manifest() {
        let model = "claude-opus-5-5";
        let manifest = model_info("anthropic", model, None, &PriceOverrides::new());
        assert_eq!(manifest.price_source, Some(PriceSource::Manifest));
        assert_eq!(manifest.price.as_ref().map(|p| p.input), Some(4.0));
        assert!(manifest.price_url.as_deref().is_some_and(|u| u.starts_with("https://")));

        let found = DiscoveredModel {
            id: model.into(),
            context_tokens: Some(123),
            price: Some(price(1.0, 2.0, None)),
            ..Default::default()
        };
        let provider = model_info("anthropic", model, Some(&found), &PriceOverrides::new());
        assert_eq!(provider.price_source, Some(PriceSource::Provider));
        assert_eq!(provider.context_tokens, Some(123), "discovered limits win");
        assert_eq!(provider.max_output_tokens, Some(128_000), "the manifest fills the rest");
        assert_eq!(provider.price_url, None);
        assert!(provider.capabilities.contains(&Capability::Tools), "manifest capabilities are kept");

        let mut overrides = PriceOverrides::new();
        overrides.insert(format!("anthropic:{model}"), price(9.0, 9.0, None));
        let own = model_info("anthropic", model, Some(&found), &overrides);
        assert_eq!(own.price_source, Some(PriceSource::Override));
        assert_eq!(own.price.map(|p| p.input), Some(9.0));
    }

    #[test]
    fn overrides_match_provider_and_patterns() {
        let mut o = PriceOverrides::new();
        o.insert("ollama:*".into(), price(0.0, 0.0, None));
        o.insert("ollama:qwen*".into(), price(1.0, 1.0, None));
        o.insert("broken-key".into(), price(5.0, 5.0, None));
        assert_eq!(price_override(&o, "ollama", "llama3").map(|p| p.input), Some(0.0));
        assert_eq!(price_override(&o, "Ollama", "qwen3:8b").map(|p| p.input), Some(1.0));
        assert_eq!(price_override(&o, "lmstudio", "qwen3"), None);
    }

    #[test]
    fn manifests_have_dated_sources_for_every_price() {
        for m in Registry::builtin().all() {
            for spec in &m.models {
                if spec.price.is_some() {
                    assert!(spec.price_source.as_deref().is_some_and(|u| u.starts_with("https://")), "{}", spec.id);
                    let date = spec.price_checked.as_deref().unwrap_or("");
                    assert!(date.len() == 10 && date.as_bytes()[4] == b'-', "{}: price_checked {date:?}", spec.id);
                }
            }
        }
        let anthropic = Registry::builtin().get("anthropic").unwrap();
        assert!(anthropic.model_spec("claude-haiku-4-5-20251001").is_some());
        assert!(anthropic.model_spec("claude-fable-5").is_some_and(|s| s.id == "claude-fable-5"));
    }

    /// One OpenRouter model object in the documented shape (openrouter.ai/docs/models).
    fn openrouter_fixture() -> Value {
        json!({ "data": [
            {
                "id": "vendor/vision-model",
                "canonical_slug": "vendor/vision-model-2026",
                "name": "Vendor: Vision Model",
                "created": 1760000000,
                "context_length": 400000,
                "architecture": {
                    "input_modalities": ["file", "image", "text"],
                    "output_modalities": ["text"],
                    "tokenizer": "Other",
                    "instruct_type": null
                },
                "pricing": {
                    "prompt": "0.000003",
                    "completion": "0.000015",
                    "request": "0",
                    "image": "0",
                    "web_search": "0",
                    "internal_reasoning": "0",
                    "input_cache_read": "0.0000003",
                    "input_cache_write": "0.00000375"
                },
                "top_provider": { "context_length": 400000, "max_completion_tokens": 64000, "is_moderated": false },
                "per_request_limits": null,
                "supported_parameters": ["tools", "tool_choice", "max_tokens", "temperature"]
            },
            {
                "id": "openrouter/auto",
                "context_length": 2000000,
                "architecture": { "input_modalities": ["text"], "output_modalities": ["text"] },
                "pricing": { "prompt": "-1", "completion": "-1" },
                "top_provider": { "context_length": null, "max_completion_tokens": null }
            },
            {
                "id": "vendor/free-model:free",
                "context_length": 32768,
                "architecture": { "input_modalities": ["text"], "output_modalities": ["text"] },
                "pricing": { "prompt": "0", "completion": "0" }
            }
        ]})
    }

    #[test]
    fn parses_openrouter_metadata() {
        let models = parse_models(&openrouter_fixture(), "id").unwrap();
        assert_eq!(models.len(), 3);
        let auto = &models[0];
        assert_eq!(auto.id, "openrouter/auto");
        assert_eq!(auto.price, None, "-1 means no fixed price");
        assert_eq!(auto.max_output_tokens, None);
        let free = &models[1];
        assert_eq!(free.price, Some(price(0.0, 0.0, None)));
        let v = &models[2];
        assert_eq!(v.id, "vendor/vision-model");
        assert_eq!(v.context_tokens, Some(400_000));
        assert_eq!(v.max_output_tokens, Some(64_000));
        assert_eq!(v.capabilities, [Capability::Text, Capability::Vision, Capability::Tools]);
        let mut want = price(3.0, 15.0, Some(0.3));
        want.cache_write_input = Some(3.75);
        assert_eq!(v.price, Some(want));
    }

    #[test]
    fn image_output_is_the_image_capability() {
        let body = json!({ "data": [
            { "id": "vendor/image-only", "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["image"] } },
            { "id": "vendor/chat-and-image", "architecture": { "input_modalities": ["text", "image"], "output_modalities": ["image", "text"] } }
        ]});
        let models = parse_models(&body, "id").unwrap();
        assert_eq!(models[0].capabilities, [Capability::Text, Capability::Vision, Capability::Image]);
        assert_eq!(models[1].capabilities, [Capability::Vision, Capability::Image], "no text output");
        assert_eq!(serde_json::to_value(Capability::Image).unwrap(), json!("image"));
        assert_eq!(Capability::Image.name(), "image");
        let spec: ModelSpec = serde_yaml::from_str("{ id: m, capabilities: [image] }").unwrap();
        assert_eq!(spec.capabilities, [Capability::Image]);
    }

    #[test]
    fn manifests_declare_image_models() {
        let none = PriceOverrides::new();
        let openai = model_info("openai", "gpt-image-2.6-flare", None, &none);
        assert_eq!(openai.capabilities, [Capability::Image]);
        assert_eq!(openai.price.map(|p| (p.input, p.output)), Some((5.0, 30.0)));
        let gemini = model_info("google", "models/gemini-3.1-flash-image", None, &none);
        assert_eq!(gemini.capabilities, [Capability::Image]);
        assert_eq!(gemini.price.map(|p| p.output), Some(60.0));
        let unpriced = model_info("google", "gemini-3-pro-image-preview", None, &none);
        assert_eq!((unpriced.capabilities.as_slice(), unpriced.price), ([Capability::Image].as_slice(), None));
    }

    #[test]
    fn parses_anthropic_metadata_and_plain_lists() {
        let body = json!({ "data": [
            { "id": "claude-opus-5-5", "type": "model", "max_input_tokens": 1000000, "max_tokens": 128000,
              "capabilities": { "image_input": { "supported": true }, "pdf_input": { "supported": true } } },
            { "id": "claude-unknown", "type": "model", "max_input_tokens": null, "max_tokens": 0, "capabilities": null }
        ]});
        let models = parse_models(&body, "id").unwrap();
        assert_eq!(models[0].context_tokens, Some(1_000_000));
        assert_eq!(models[0].max_output_tokens, Some(128_000));
        assert_eq!(models[0].capabilities, [Capability::Text, Capability::Vision]);
        assert_eq!(models[1], DiscoveredModel { id: "claude-unknown".into(), ..Default::default() });
        let plain = parse_models(&json!({ "models": [{ "name": "b" }, { "name": "a" }] }), "name").unwrap();
        assert_eq!(plain.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(parse_models(&json!({ "oops": 1 }), "id").is_err());
    }

    #[test]
    fn cache_round_trips_and_expires() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache").join("x.json");
        assert!(ModelCache::load(&path).is_none());
        let cache = ModelCache {
            schema_version: ModelCache::SCHEMA_VERSION,
            fetched_at_ms: 1_000,
            provider: "openrouter".into(),
            base_url: "https://openrouter.ai/api/v1".into(),
            models: parse_models(&openrouter_fixture(), "id").unwrap(),
        };
        cache.save(&path).unwrap();
        let back = ModelCache::load(&path).unwrap();
        assert_eq!(back.models, cache.models);
        assert!(back.get("vendor/vision-model").is_some());
        let url = "https://openrouter.ai/api/v1";
        assert!(back.is_fresh(1_000 + CACHE_MAX_AGE_MS - 1, url));
        assert!(!back.is_fresh(1_000 + CACHE_MAX_AGE_MS, url), "expired after 24 h");
        assert!(!back.is_fresh(500, url), "a clock that went back counts as stale");
        assert!(!back.is_fresh(2_000, "http://localhost:1234/v1"), "another base URL");
        std::fs::write(&path, r#"{"schema_version":99}"#).unwrap();
        assert!(ModelCache::load(&path).is_none());
    }
}
