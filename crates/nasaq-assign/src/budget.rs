//! What a brick is expected to cost (mimar.md §5: `ai_cost_usd` is computed from `ai_turns` and the
//! assigned model's price), and the plan's total against its caps. Prices come from the model
//! list; a model without one is never counted as free.
//!
//! Per brick, with `n` = `ai_turns` (at least 1) and `k` = context files and contracts (at most 20):
//! context `c = 8000 + 1500·k`; fresh input `c + 1500·n`; cached input `(n−1)·c + 1500·n(n−1)/2`
//! (each turn re-reads what came before); output `600·n`; plus one verifier pass of `c + 20000`
//! input and `2000` output tokens.

use nasaq_mimar::Node;

use crate::inputs::{Pool, Price};
use crate::model::{CostEstimate, usd};

/// Tokens every agent session starts with: system prompt, tools, rules.
pub const BASE_CONTEXT: u64 = 8_000;
/// Tokens each context file or contract adds.
pub const PER_CONTEXT_FILE: u64 = 1_500;
/// New input tokens per turn (tool results, the agent's reads).
pub const PER_TURN_INPUT: u64 = 1_500;
/// Output tokens per turn.
pub const PER_TURN_OUTPUT: u64 = 600;
/// Extra input tokens for the verifier (the diff and the evidence).
pub const VERIFY_INPUT: u64 = 20_000;
/// The verifier's output tokens.
pub const VERIFY_OUTPUT: u64 = 2_000;

fn cost(p: &Price, fresh: u64, cached: u64, out: u64) -> f64 {
    (fresh as f64 * p.input + cached as f64 * p.cached_input.unwrap_or(p.input) + out as f64 * p.output) / 1_000_000.0
}

/// The context a brick's sessions start with.
pub fn context_tokens(brick: &Node) -> u64 {
    let k = brick.context.as_ref().map(|c| c.files.len() + c.contracts.len()).unwrap_or(0).min(20) as u64;
    BASE_CONTEXT + PER_CONTEXT_FILE * k
}

/// The estimate for `brick` on `model` with its verifier on `verifier` (`None`: a person does the
/// work, so only the verifier costs anything).
pub fn estimate(brick: &Node, pool: &Pool, model: Option<&str>, verifier: Option<&str>, human: bool) -> CostEstimate {
    let n = brick.estimate.as_ref().map(|e| e.ai_turns).unwrap_or(0).max(1) as u64;
    let c = context_tokens(brick);
    let price = |id: Option<&str>| id.and_then(|m| pool.get(m)).and_then(|m| m.price.clone());
    let (fresh, cached, out) = if human {
        (0, 0, 0)
    } else {
        (c + PER_TURN_INPUT * n, (n - 1) * c + PER_TURN_INPUT * n * (n - 1) / 2, PER_TURN_OUTPUT * n)
    };
    let model_usd = if human { Some(0.0) } else { price(model).map(|p| usd(cost(&p, fresh, cached, out))) };
    let verifier_usd = price(verifier).map(|p| usd(cost(&p, c + VERIFY_INPUT, 0, VERIFY_OUTPUT)));
    let ai_cost_usd = match (model_usd, verifier_usd) {
        (Some(a), Some(b)) => Some(usd(a + b)),
        _ => None,
    };
    CostEstimate {
        ai_turns: if human { 0 } else { n as u32 },
        input_tokens: fresh,
        cached_input_tokens: cached,
        output_tokens: out,
        model_usd,
        verifier_usd,
        ai_cost_usd,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{brick, pool};

    #[test]
    fn the_formula_and_its_prices() {
        let mut b = brick("1.1.1.1", &["a.rs"]);
        b.estimate.as_mut().unwrap().ai_turns = 25;
        b.context.as_mut().unwrap().files = vec!["a.rs".into(), "b.rs".into()];
        let p = pool();
        let e = estimate(&b, &p, Some("anthropic:claude-sonnet-5-5"), Some("anthropic:claude-opus-5-5"), false);
        assert_eq!((e.input_tokens, e.cached_input_tokens, e.output_tokens), (48_500, 714_000, 15_000));
        // 48 500 × $2 + 714 000 × $0.10 + 15 000 × $10 per million.
        assert_eq!(e.model_usd, Some(0.3184));
        // Opus verifier: 31 000 × $4 + 2 000 × $20 per million.
        assert_eq!(e.verifier_usd, Some(0.164));
        assert_eq!(e.ai_cost_usd, Some(0.4824));
    }

    #[test]
    fn no_price_means_no_number_and_a_person_costs_only_the_review() {
        let b = brick("1.1.1.1", &["a.rs"]);
        let p = pool();
        let e = estimate(&b, &p, Some("ollama:qwen3:8b"), Some("anthropic:claude-sonnet-5-5"), false);
        assert_eq!((e.model_usd, e.ai_cost_usd), (None, None));
        assert!(e.verifier_usd.is_some());
        let h = estimate(&b, &p, None, Some("anthropic:claude-sonnet-5-5"), true);
        assert_eq!((h.ai_turns, h.model_usd), (0, Some(0.0)));
        assert_eq!(h.ai_cost_usd, h.verifier_usd);
    }
}
