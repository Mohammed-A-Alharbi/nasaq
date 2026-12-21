//! Routes the user hasn't set, filled from the models they have (ADR 0021).
//!
//! NASAQ works with any mix of providers: all Claude, all OpenAI, only local models, or several.
//! So `fast`, `balanced` and `smart` are never assumed to exist: each unset route is filled from the
//! connected models, by how strong each one is:
//!
//! 1. the manifest's `tier`, when it records one;
//! 2. else the price (a blend of input and output, USD per million tokens);
//! 3. else, for a local model, its size in the name (`qwen3:8b`, `llama3.3:70b`);
//! 4. else `balanced`.
//!
//! Within a tier the user's default provider comes first, then the strategy's order, then the
//! manifest's order (newest first). When no model has a route's tier, the nearest tier is used,
//! upward for `smart` and downward for `fast`. Every choice keeps a reason, so nothing is silent.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use nasaq_providers::Tier;
use serde::{Deserialize, Serialize};

/// How unset routes are filled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    /// The best model of each tier; cloud and local alike, the user's default provider first.
    #[default]
    Quality,
    /// Within a tier, the cheapest model first, so a free local model wins a tie.
    Cost,
    /// Only local models (also forced by a project's `local_only`).
    Local,
    /// Don't fill routes: an unset route stays unset.
    Off,
}

impl Strategy {
    /// The lower-case name used in settings and output.
    pub fn name(self) -> &'static str {
        match self {
            Self::Quality => "quality",
            Self::Cost => "cost",
            Self::Local => "local",
            Self::Off => "off",
        }
    }
}

/// A model that could fill a route.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Candidate {
    /// The connection name (`anthropic`, `work-openai`, `ollama`).
    pub provider: String,
    /// The model ID.
    pub model: String,
    /// Runs on this computer or the local network.
    pub local: bool,
    /// Capability names (`text`, `tools`, `vision`, `image`); empty means unknown.
    pub capabilities: Vec<String>,
    /// The manifest's tier, if any.
    pub tier: Option<Tier>,
    /// USD per million input and output tokens, if known.
    pub price: Option<(f64, f64)>,
    /// Position in the provider's manifest (newest first), if listed.
    pub rank: Option<usize>,
    /// The provider is the user's default provider.
    pub default_provider: bool,
}

/// An unset route and the model chosen for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutoRoute {
    /// `provider:model`.
    pub binding: String,
    /// Why this model ("smart by its manifest tier; anthropic is your default provider").
    pub reason: String,
}

/// The routes NASAQ fills when unset.
pub const ROUTES: [(&str, Tier); 3] = [("fast", Tier::Fast), ("balanced", Tier::Balanced), ("smart", Tier::Smart)];

/// Blended price: three input tokens for every output token, as agent turns read far more than
/// they write.
fn blended((input, output): (f64, f64)) -> f64 {
    (3.0 * input + output) / 4.0
}

/// The tier a price stands for. Bands are wide on purpose; a manifest `tier` overrides them.
fn tier_by_price(price: (f64, f64)) -> Tier {
    match blended(price) {
        b if b < 1.5 => Tier::Fast,
        b if b < 6.0 => Tier::Balanced,
        b if b < 12.0 => Tier::Smart,
        _ => Tier::Frontier,
    }
}

/// Billions of parameters in a local model's name: `qwen3:8b`, `llama-3.3-70b`, `phi4-14b-q4`.
pub fn size_in_name(model: &str) -> Option<f64> {
    let lower = model.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut best = None;
    for (i, &c) in bytes.iter().enumerate() {
        if c != b'b' || i == 0 || !bytes[i - 1].is_ascii_digit() {
            continue;
        }
        // The `b` ends the name or a part of it (`8b`, `8b-instruct`, `8b:q4`).
        if bytes.get(i + 1).is_some_and(|n| n.is_ascii_alphanumeric()) {
            continue;
        }
        let start = lower[..i].rfind(|ch: char| !(ch.is_ascii_digit() || ch == '.')).map_or(0, |s| s + 1);
        if let Ok(n) = lower[start..i].parse::<f64>() {
            best = Some(n);
        }
    }
    best
}

fn tier_by_size(size: f64) -> Tier {
    match size {
        s if s <= 14.0 => Tier::Fast,
        s if s <= 40.0 => Tier::Balanced,
        _ => Tier::Smart,
    }
}

/// A candidate's tier and how it was judged.
fn judge(c: &Candidate) -> (Tier, String) {
    if let Some(t) = c.tier {
        return (t, "its manifest tier".into());
    }
    if let Some(p) = c.price.filter(|_| !c.local) {
        return (tier_by_price(p), format!("its price (${:.2}/M blended)", blended(p)));
    }
    if let Some(s) = size_in_name(&c.model) {
        return (tier_by_size(s), format!("its size ({s}B)"));
    }
    (Tier::Balanced, "default, as nothing about it is known".into())
}

fn usable(c: &Candidate) -> bool {
    let caps = &c.capabilities;
    // Image- or embedding-only models can't run a role.
    !(caps.iter().any(|x| x == "image" || x == "embed") && !caps.iter().any(|x| x == "text" || x == "tools"))
}

fn has_tools(c: &Candidate) -> bool {
    c.capabilities.iter().any(|x| x == "tools")
}

/// Fills each route of [`ROUTES`] that `set` doesn't name. `local_only` keeps only local models.
pub fn fill(
    candidates: &[Candidate],
    set: &BTreeMap<String, String>,
    strategy: Strategy,
    local_only: bool,
) -> BTreeMap<String, AutoRoute> {
    let strategy = if local_only { Strategy::Local } else { strategy };
    let mut out = BTreeMap::new();
    if strategy == Strategy::Off {
        return out;
    }
    let mut pool: Vec<&Candidate> =
        candidates.iter().filter(|c| usable(c) && (strategy != Strategy::Local || c.local)).collect();
    // Agents need tools; models known to have them come first, the rest only when there's nothing else.
    if pool.iter().any(|c| has_tools(c)) {
        pool.retain(|c| has_tools(c) || c.capabilities.is_empty());
    }
    if pool.is_empty() {
        return out;
    }
    let judged: Vec<(&Candidate, Tier, String)> = pool
        .into_iter()
        .map(|c| {
            let (t, why) = judge(c);
            (c, t, why)
        })
        .collect();
    for (route, want) in ROUTES {
        if set.contains_key(route) {
            continue;
        }
        // Exact tier first; else the nearest one, upward for smart, downward for fast.
        let order: Vec<Tier> = match want {
            Tier::Fast => vec![Tier::Fast, Tier::Balanced, Tier::Smart, Tier::Frontier],
            Tier::Balanced => vec![Tier::Balanced, Tier::Smart, Tier::Fast, Tier::Frontier],
            Tier::Smart => vec![Tier::Smart, Tier::Frontier, Tier::Balanced, Tier::Fast],
            Tier::Frontier => vec![Tier::Frontier, Tier::Smart, Tier::Balanced, Tier::Fast],
        };
        let Some((tier, picks)) = order.iter().find_map(|t| {
            let p: Vec<_> = judged.iter().filter(|(_, jt, _)| jt == t).collect();
            (!p.is_empty()).then_some((*t, p))
        }) else {
            continue;
        };
        let mut picks = picks;
        picks.sort_by(|(a, _, _), (b, _, _)| {
            let price = |c: &Candidate| if c.local { 0.0 } else { c.price.map_or(f64::MAX, blended) };
            let default_first = b.default_provider.cmp(&a.default_provider);
            let first = match strategy {
                // Cheapest first, so a free local model wins; the default provider breaks a tie.
                Strategy::Cost | Strategy::Local => price(a).total_cmp(&price(b)).then(default_first),
                // The default provider first, then a model whose tier a manifest records over one
                // judged by price or size, then cloud over local.
                _ => default_first.then(b.tier.is_some().cmp(&a.tier.is_some())).then(a.local.cmp(&b.local)),
            };
            // Then the manifest's order (newest first); for quality, the stronger (pricier) model
            // of two the manifest doesn't order.
            let stronger =
                if matches!(strategy, Strategy::Quality) { price(b).total_cmp(&price(a)) } else { Ordering::Equal };
            first
                .then(a.rank.unwrap_or(usize::MAX).cmp(&b.rank.unwrap_or(usize::MAX)))
                .then(stronger)
                .then(a.provider.cmp(&b.provider))
                .then(a.model.cmp(&b.model))
        });
        let (c, _, why) = picks[0];
        let mut reason = if tier == want {
            format!("{} by {why}", tier.name())
        } else {
            format!("no {} model connected; the nearest is {} by {why}", want.name(), tier.name())
        };
        if c.default_provider {
            reason.push_str(&format!("; {} is your default provider", c.provider));
        }
        if local_only {
            reason.push_str("; this project is local only");
        } else if strategy != Strategy::Quality {
            reason.push_str(&format!("; strategy {}", strategy.name()));
        }
        out.insert(route.to_string(), AutoRoute { binding: format!("{}:{}", c.provider, c.model), reason });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(provider: &str, model: &str, tier: Option<Tier>, price: Option<(f64, f64)>, local: bool) -> Candidate {
        Candidate {
            provider: provider.into(),
            model: model.into(),
            local,
            capabilities: vec!["text".into(), "tools".into()],
            tier,
            price,
            rank: None,
            default_provider: false,
        }
    }

    fn claude() -> Vec<Candidate> {
        let mut v = vec![
            cand("anthropic", "claude-fable-5-2", Some(Tier::Frontier), Some((8.0, 40.0)), false),
            cand("anthropic", "claude-opus-5-5", Some(Tier::Smart), Some((4.0, 20.0)), false),
            cand("anthropic", "claude-sonnet-5-5", Some(Tier::Balanced), Some((2.0, 10.0)), false),
            cand("anthropic", "claude-haiku-5-5", Some(Tier::Fast), Some((0.1, 0.5)), false),
            cand("anthropic", "claude-sonnet-5", Some(Tier::Balanced), Some((2.0, 10.0)), false),
            cand("anthropic", "claude-haiku-4-5", Some(Tier::Fast), Some((1.0, 5.0)), false),
        ];
        for (i, c) in v.iter_mut().enumerate() {
            c.rank = Some(i);
            c.default_provider = true;
        }
        v
    }

    fn openai() -> Vec<Candidate> {
        let mut v = vec![
            cand("openai", "gpt-6.3-astra", None, Some((8.0, 40.0)), false),
            cand("openai", "gpt-6.2-sol", None, Some((2.0, 10.0)), false),
            cand("openai", "gpt-6.1-terra", None, Some((1.0, 5.0)), false),
            cand("openai", "gpt-6-luna", None, Some((0.1, 0.5)), false),
        ];
        for (i, c) in v.iter_mut().enumerate() {
            c.rank = Some(i);
        }
        v
    }

    fn local() -> Vec<Candidate> {
        vec![
            cand("ollama", "qwen3:8b", None, None, true),
            cand("ollama", "qwen3:32b", None, None, true),
            cand("ollama", "llama3.3:70b", None, None, true),
        ]
    }

    fn pick(c: &[Candidate], s: Strategy) -> BTreeMap<String, String> {
        fill(c, &BTreeMap::new(), s, false).into_iter().map(|(k, v)| (k, v.binding)).collect()
    }

    #[test]
    fn all_claude_uses_the_manifest_tiers_and_the_newest_model() {
        let r = pick(&claude(), Strategy::Quality);
        assert_eq!(r["fast"], "anthropic:claude-haiku-5-5");
        assert_eq!(r["balanced"], "anthropic:claude-sonnet-5-5");
        assert_eq!(r["smart"], "anthropic:claude-opus-5-5");
    }

    #[test]
    fn all_openai_is_judged_by_price_and_smart_falls_up_to_the_strongest() {
        let r = pick(&openai(), Strategy::Quality);
        assert_eq!(r["fast"], "openai:gpt-6-luna");
        assert_eq!(r["balanced"], "openai:gpt-6.2-sol");
        assert_eq!(r["smart"], "openai:gpt-6.3-astra");
        let why = fill(&openai(), &BTreeMap::new(), Strategy::Quality, false);
        assert!(why["smart"].reason.contains("nearest is frontier"), "{}", why["smart"].reason);
    }

    #[test]
    fn all_local_is_judged_by_size() {
        let r = pick(&local(), Strategy::Quality);
        assert_eq!(r["fast"], "ollama:qwen3:8b");
        assert_eq!(r["balanced"], "ollama:qwen3:32b");
        assert_eq!(r["smart"], "ollama:llama3.3:70b");
    }

    #[test]
    fn mixed_quality_prefers_the_default_provider_and_cost_prefers_free_local_models() {
        let mut all = claude();
        all.extend(local());
        all.extend(openai());
        let q = pick(&all, Strategy::Quality);
        assert_eq!(q["fast"], "anthropic:claude-haiku-5-5");
        assert_eq!(q["smart"], "anthropic:claude-opus-5-5");
        let c = pick(&all, Strategy::Cost);
        assert_eq!(c["fast"], "ollama:qwen3:8b");
        assert_eq!(c["balanced"], "ollama:qwen3:32b");
    }

    #[test]
    fn local_only_never_picks_a_cloud_model() {
        let mut all = claude();
        all.extend(local());
        let r = fill(&all, &BTreeMap::new(), Strategy::Quality, true);
        assert!(r.values().all(|a| a.binding.starts_with("ollama:")), "{r:?}");
        assert!(r["smart"].reason.contains("local only"));
        assert!(fill(&claude(), &BTreeMap::new(), Strategy::Local, false).is_empty());
    }

    #[test]
    fn one_model_fills_every_route_and_set_routes_are_left_alone() {
        let one = vec![cand("deepseek", "deepseek-flash", None, None, false)];
        let r = pick(&one, Strategy::Quality);
        assert_eq!(r.len(), 3);
        assert!(r.values().all(|b| b == "deepseek:deepseek-flash"));
        let set = BTreeMap::from([("smart".to_string(), "anthropic:claude-opus-5-5".to_string())]);
        let r = fill(&claude(), &set, Strategy::Quality, false);
        assert!(!r.contains_key("smart"));
        assert!(fill(&claude(), &BTreeMap::new(), Strategy::Off, false).is_empty());
    }

    #[test]
    fn image_only_models_and_models_without_tools_are_skipped() {
        let mut v = openai();
        v.push(Candidate {
            capabilities: vec!["image".into()],
            ..cand("openai", "gpt-image-2", None, Some((5.0, 30.0)), false)
        });
        v.push(Candidate {
            capabilities: vec!["text".into()],
            ..cand("openai", "text-only", Some(Tier::Smart), None, false)
        });
        let r = pick(&v, Strategy::Quality);
        assert!(r.values().all(|b| b != "openai:gpt-image-2" && b != "openai:text-only"), "{r:?}");
    }

    #[test]
    fn without_a_manifest_order_quality_takes_the_stronger_model_of_a_tier() {
        let v = vec![
            cand("custom", "cheap-mid", None, Some((1.0, 5.0)), false),
            cand("custom", "pricey-mid", None, Some((2.0, 10.0)), false),
        ];
        assert_eq!(pick(&v, Strategy::Quality)["balanced"], "custom:pricey-mid");
        assert_eq!(pick(&v, Strategy::Cost)["balanced"], "custom:cheap-mid");
    }

    #[test]
    fn a_router_model_with_a_known_tier_beats_one_judged_by_price() {
        let v = vec![
            cand("openrouter", "someone/odd-mid", None, Some((3.0, 12.0)), false),
            cand("openrouter", "anthropic/claude-sonnet-5.5", Some(Tier::Balanced), Some((2.0, 10.0)), false),
        ];
        assert_eq!(pick(&v, Strategy::Quality)["balanced"], "openrouter:anthropic/claude-sonnet-5.5");
    }

    #[test]
    fn sizes_are_read_from_local_model_names() {
        assert_eq!(size_in_name("qwen3:8b"), Some(8.0));
        assert_eq!(size_in_name("llama-3.3-70b-instruct"), Some(70.0));
        assert_eq!(size_in_name("phi4:14b-q4_K_M"), Some(14.0));
        assert_eq!(size_in_name("gemma3:2.5b"), Some(2.5));
        assert_eq!(size_in_name("mistral-small"), None);
        assert_eq!(size_in_name("bge-m3"), None);
    }
}
