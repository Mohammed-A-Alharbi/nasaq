//! Model prices and the cost of each call, for sessions and `nasaq provider models`.
//!
//! The price of a model comes from the user's `prices` in the config, else from what the
//! provider's `/models` endpoint sent (cached for a day), else from the provider manifest
//! (`nasaq_providers::model_info`). A call without a known price has an unknown cost, shown as `$?`.

use std::time::Duration;

use futures_util::future::BoxFuture;
use nasaq_agent_runtime::{AgentEvent, AgentIo, Approval, ApprovalRequest};
use nasaq_domain::Usage;
use nasaq_providers::models::price_override;
use nasaq_providers::{Connection, DiscoveredModel, ModelCache, ModelInfo, PriceOverrides, PriceSource, format_usd};
use serde::{Deserialize, Serialize};

use crate::config::{Config, ProviderConnection};

/// How long a session waits for a provider's model list before going without it.
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);

/// What `model` on connection `p` costs, using `discovered` metadata if given.
///
/// Overrides are looked up as `"<connection name>:<model>"`, then `"<provider id>:<model>"`.
pub(crate) fn lookup(
    prices: &PriceOverrides,
    p: &ProviderConnection,
    model: &str,
    discovered: Option<&DiscoveredModel>,
) -> ModelInfo {
    let mut info = nasaq_providers::model_info(&p.manifest_id, model, discovered, prices);
    if let Some(own) = price_override(prices, &p.name, model) {
        info.price = Some(own.clone());
        info.price_source = Some(PriceSource::Override);
        info.price_url = None;
        info.price_checked = None;
    }
    info
}

/// The model info a session uses. Reads the cached model list; fetches it (once a day at most,
/// and only when nothing else gives a price) for providers such as OpenRouter that send prices.
pub(crate) async fn resolve(
    http: &reqwest::Client,
    p: &ProviderConnection,
    conn: &Connection<'static>,
    model: &str,
) -> ModelInfo {
    let prices = Config::load().map(|c| c.prices).unwrap_or_default();
    let path = ModelCache::path_for(&p.name).ok();
    let cache = path.as_deref().and_then(ModelCache::load).filter(|c| c.base_url == conn.base_url);
    let info = lookup(&prices, p, model, cache.as_ref().and_then(|c| c.get(model)));
    let fresh = cache.as_ref().is_some_and(|c| c.is_fresh(nasaq_storage::now_ms(), &conn.base_url));
    if info.price.is_some() || fresh {
        return info;
    }
    let Some(path) = path else { return info };
    match tokio::time::timeout(FETCH_TIMEOUT, conn.discover_cached(http, &path, false)).await {
        Ok(Ok(models)) => lookup(&prices, p, model, models.iter().find(|m| m.id == model)),
        _ => info,
    }
}

/// Running cost of a conversation: dollars for priced calls, and how many calls had no price.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct CostTally {
    /// USD spent on calls with a known price.
    pub usd: f64,
    /// Calls with a known price.
    pub priced: u32,
    /// Calls whose price was unknown.
    pub unpriced: u32,
}

impl CostTally {
    /// Count one call costing `cost` (`None`: unknown).
    pub(crate) fn add(&mut self, cost: Option<f64>) {
        match cost {
            Some(c) => {
                self.usd += c;
                self.priced += 1;
            }
            None => self.unpriced += 1,
        }
    }

    /// The total, or `None` when any call had no price.
    pub(crate) fn total(&self) -> Option<f64> {
        (self.unpriced == 0).then_some(self.usd)
    }

    /// What was added since `before`.
    pub(crate) fn since(&self, before: &CostTally) -> CostTally {
        CostTally {
            usd: (self.usd - before.usd).max(0.0),
            priced: self.priced.saturating_sub(before.priced),
            unpriced: self.unpriced.saturating_sub(before.unpriced),
        }
    }

    /// `$0.0123`, or `$?` when any call had no price.
    pub(crate) fn display(&self) -> String {
        format_usd(self.total())
    }

    /// The tally for a saved conversation: its own, or unknown if it used tokens before costs
    /// were recorded.
    pub(crate) fn of_saved(saved: Option<CostTally>, usage: &Usage) -> CostTally {
        match saved {
            Some(t) => t,
            None if usage.input_tokens + usage.output_tokens > 0 => CostTally { unpriced: 1, ..Default::default() },
            None => CostTally::default(),
        }
    }
}

/// One request of this session, for `/usage`.
#[derive(Debug, Clone)]
pub(crate) struct RequestCost {
    /// The model that answered.
    pub model: String,
    /// Tokens of all its calls.
    pub usage: Usage,
    /// Its cost; `None` when a call had no price.
    pub cost: Option<f64>,
}

/// Lines for `/usage`: each request of this session, then the conversation's total.
pub(crate) fn usage_report(requests: &[RequestCost], usage: &Usage, total: &CostTally) -> Vec<String> {
    let mut lines: Vec<String> = requests
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!(
                "#{:<3} {:<28} ↑ {} ({} cached) ↓ {}  {}",
                i + 1,
                r.model,
                r.usage.input_tokens,
                r.usage.cached_input_tokens,
                r.usage.output_tokens,
                format_usd(r.cost)
            )
        })
        .collect();
    lines.push(format!(
        "Conversation: {} in ({} cached) · {} out · {}{}",
        usage.input_tokens,
        usage.cached_input_tokens,
        usage.output_tokens,
        total.display(),
        if total.unpriced > 0 { " (some calls have no known price; set one with `prices` in the config)" } else { "" }
    ));
    lines
}

/// Passes agent events on, adding the cost of each model call to a tally.
pub(crate) struct Costing<'a> {
    pub(crate) inner: &'a mut dyn AgentIo,
    pub(crate) info: Option<&'a ModelInfo>,
    pub(crate) tally: &'a mut CostTally,
}

impl AgentIo for Costing<'_> {
    fn event(&mut self, ev: &AgentEvent) {
        if let AgentEvent::Usage { usage } = ev {
            self.tally.add(self.info.and_then(|i| i.cost(usage)));
        }
        self.inner.event(ev);
    }

    fn checkpoint(&mut self, messages: &[nasaq_domain::Message], usage: Usage) {
        self.inner.checkpoint(messages, usage);
    }

    fn approve<'a>(&'a mut self, req: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
        self.inner.approve(req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nasaq_providers::Price;

    fn conn(name: &str, manifest: &str) -> ProviderConnection {
        ProviderConnection {
            name: name.into(),
            manifest_id: manifest.into(),
            base_url: None,
            secret: None,
            fingerprint: None,
            default_model: None,
        }
    }

    fn price(input: f64) -> Price {
        Price { input, output: input, cached_input: None, cache_write_input: None, long_context: None }
    }

    #[test]
    fn connection_name_override_wins_over_provider_id() {
        let mut prices = PriceOverrides::new();
        prices.insert("custom:my-model".into(), price(1.0));
        prices.insert("work:my-model".into(), price(2.0));
        let info = lookup(&prices, &conn("work", "custom"), "my-model", None);
        assert_eq!(info.price.map(|p| p.input), Some(2.0));
        let info = lookup(&prices, &conn("home", "custom"), "my-model", None);
        assert_eq!(info.price.map(|p| p.input), Some(1.0));
        assert_eq!(info.price_source, Some(PriceSource::Override));
        let info = lookup(&prices, &conn("home", "custom"), "other", None);
        assert_eq!(info.price, None);
    }

    #[test]
    fn tally_is_unknown_once_any_call_has_no_price() {
        let mut t = CostTally::default();
        assert_eq!(t.display(), "$0.0000");
        t.add(Some(0.01));
        t.add(Some(0.0023));
        assert_eq!(t.display(), "$0.0123");
        let before = t;
        t.add(None);
        assert_eq!(t.display(), "$?");
        let turn = t.since(&before);
        assert_eq!((turn.priced, turn.unpriced, turn.total()), (0, 1, None));
    }

    #[test]
    fn saved_conversations_without_costs_are_unknown() {
        let used = Usage { input_tokens: 5, output_tokens: 1, ..Usage::default() };
        assert_eq!(CostTally::of_saved(None, &used).total(), None);
        assert_eq!(CostTally::of_saved(None, &Usage::default()).total(), Some(0.0));
        let saved = CostTally { usd: 0.5, priced: 2, unpriced: 0 };
        assert_eq!(CostTally::of_saved(Some(saved), &used), saved);
    }

    struct Sink(usize);

    impl AgentIo for Sink {
        fn event(&mut self, _: &AgentEvent) {
            self.0 += 1;
        }

        fn approve<'a>(&'a mut self, _: &'a ApprovalRequest) -> BoxFuture<'a, Approval> {
            Box::pin(async { Approval::Once })
        }
    }

    #[test]
    fn costing_prices_each_call_and_passes_events_on() {
        let info = nasaq_providers::model_info("anthropic", "claude-opus-5-5", None, &PriceOverrides::new());
        let mut sink = Sink(0);
        let mut tally = CostTally::default();
        let call = Usage {
            input_tokens: 1_000_000,
            output_tokens: 0,
            cached_input_tokens: 500_000,
            cache_write_input_tokens: 0,
            cache_reported: true,
        };
        {
            let mut io = Costing { inner: &mut sink, info: Some(&info), tally: &mut tally };
            io.event(&AgentEvent::Usage { usage: call });
            io.event(&AgentEvent::TextDelta { text: "hi".into() });
            io.event(&AgentEvent::Usage { usage: call });
        }
        assert_eq!(sink.0, 3);
        // Each call: 500k fresh at $4 + 500k cached at $0.20 per MTok = $2.10.
        assert!((tally.usd - 4.2).abs() < 1e-9, "{}", tally.usd);
        assert_eq!((tally.priced, tally.unpriced), (2, 0));
        let mut io = Costing { inner: &mut sink, info: None, tally: &mut tally };
        io.event(&AgentEvent::Usage { usage: call });
        assert_eq!(tally.total(), None);
    }
}
