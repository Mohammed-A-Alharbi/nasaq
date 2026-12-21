//! Which model a brick gets (pipeline.md §7.2, §15.1): the route for its difficulty, mapped by
//! `[routes]`, chosen only from the pool, under the hard rules: high and critical risk never
//! below `balanced`, `vision` needs a vision-capable model, a local-only project uses local models.
//! Every step that skipped a choice says why; nothing switches silently.

use crate::inputs::{Pool, PoolModel};
use crate::model::{Escalate, TIERS};

/// Failed attempts before a brick moves one route up.
pub const ESCALATE_AFTER: u32 = 2;

/// The most models in a fallback list.
const MAX_FALLBACK: usize = 3;

/// The hard rules for one brick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rules {
    /// The lowest route index allowed (1 = `balanced` for high and critical risk).
    pub floor: usize,
    pub vision: bool,
    pub local_only: bool,
}

/// Why `m` can't take a brick under `rules`, or `None` when it can.
pub fn unfit(m: &PoolModel, rules: &Rules) -> Option<String> {
    if rules.local_only && !m.local {
        return Some(format!("{} isn't local and the project is local-only", m.id));
    }
    if rules.vision && !m.has("vision") {
        return Some(format!("{} can't read images", m.id));
    }
    None
}

/// The pool model route `r` points at, or why there's none.
pub fn route_model<'a>(pool: &'a Pool, r: &str) -> Result<&'a PoolModel, String> {
    let id = pool.routes.get(r).ok_or_else(|| format!("route:{r} isn't set"))?;
    pool.get(id).ok_or_else(|| format!("route:{r} points at {id}, which isn't in the pool"))
}

/// Tier indexes to try for `tier`: itself, then up, then down to the floor.
fn order(tier: usize, floor: usize) -> Vec<usize> {
    let tier = tier.max(floor);
    let mut out: Vec<usize> = (tier..TIERS.len()).collect();
    out.extend((floor..tier).rev());
    out
}

/// The result of picking a model.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Picked {
    /// The route the model came through (or the wanted route, for a pool model with no route).
    pub route: Option<String>,
    pub resolved: Option<String>,
    pub reasons: Vec<String>,
    /// Problems with the user's setup (unset routes), shown once for the whole MIMAR+.
    pub warnings: Vec<String>,
}

/// Picks a model for route index `tier` under `rules`.
pub fn pick(pool: &Pool, tier: usize, rules: &Rules) -> Picked {
    let mut p = Picked::default();
    let want = tier.max(rules.floor);
    if want > tier {
        p.reasons.push(format!("risk: {} at least", TIERS[rules.floor]));
    }
    for t in order(tier, rules.floor) {
        let r = TIERS[t];
        match route_model(pool, r) {
            Ok(m) => match unfit(m, rules) {
                None => {
                    if t != want {
                        p.reasons.push(format!("route:{} used instead of route:{}", r, TIERS[want]));
                    }
                    p.route = Some(r.to_string());
                    p.resolved = Some(m.id.clone());
                    return p;
                }
                Some(why) => p.reasons.push(format!("route:{r} skipped: {why}")),
            },
            Err(why) => {
                if !pool.routes.contains_key(r) {
                    p.warnings
                        .push(format!("{why}; its bricks use another model (`nasaq route set {r} provider:model`)"));
                }
                p.reasons.push(why);
            }
        }
    }
    // No route fits: the default model, then any pool model that does (in a stable order).
    let mut rest: Vec<&PoolModel> = pool.models.iter().collect();
    rest.sort_by(|a, b| {
        let da = Some(&a.id) == pool.default_model.as_ref();
        let db = Some(&b.id) == pool.default_model.as_ref();
        db.cmp(&da).then_with(|| a.id.cmp(&b.id))
    });
    if let Some(m) = rest.into_iter().find(|m| unfit(m, rules).is_none()) {
        p.reasons.push(format!("no route fits; {} from the pool", m.id));
        p.route = Some(TIERS[want].to_string());
        p.resolved = Some(m.id.clone());
    }
    p
}

/// Other models for a brick on `resolved`: the routes up, then down to the floor, then the
/// default model; each fit for the rules, at most three.
pub fn fallback(pool: &Pool, tier: usize, rules: &Rules, resolved: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut ids: Vec<String> = order(tier, rules.floor)
        .into_iter()
        .filter_map(|t| route_model(pool, TIERS[t]).ok())
        .filter(|m| unfit(m, rules).is_none())
        .map(|m| m.id.clone())
        .collect();
    if let Some(d) = pool.default_model.as_ref().and_then(|d| pool.get(d)).filter(|m| unfit(m, rules).is_none()) {
        ids.push(d.id.clone());
    }
    for id in ids {
        if Some(id.as_str()) != resolved && !out.contains(&id) {
            out.push(id);
        }
    }
    out.truncate(MAX_FALLBACK);
    out
}

/// After two failed attempts: one route up, or a person from the top route.
pub fn escalate(tier: usize) -> Escalate {
    let to = TIERS.get(tier + 1).map(|t| t.to_string()).unwrap_or_else(|| "human".into());
    Escalate { after_failures: ESCALATE_AFTER, to }
}

/// The route index of a route name (`None` for a custom route).
pub fn tier_of(route: &str) -> Option<usize> {
    TIERS.iter().position(|t| *t == route)
}

/// A verifier for a brick on `brick_model`: `balanced`, or `smart` for hard or risky bricks, on a
/// different model where a route gives one. Without one it reviews on the brick's own model
/// (`different` false) rather than on an arbitrary pool model. Returns (route, model, different).
pub fn verifier(
    pool: &Pool,
    hard: bool,
    local_only: bool,
    brick_model: Option<&str>,
) -> (String, Option<String>, bool) {
    let tier = if hard { 2 } else { 1 };
    let rules = Rules { floor: 1, vision: false, local_only };
    let mut first: Option<String> = None;
    for t in order(tier, 0) {
        if let Ok(m) = route_model(pool, TIERS[t])
            && unfit(m, &rules).is_none()
        {
            if Some(m.id.as_str()) != brick_model {
                return (TIERS[tier].into(), Some(m.id.clone()), true);
            }
            first.get_or_insert(m.id.clone());
        }
    }
    let same = first.or_else(|| brick_model.map(String::from)).or_else(|| pool.default_model.clone());
    (TIERS[tier].into(), same, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::pool;

    #[test]
    fn the_route_for_the_tier_wins_and_the_floor_lifts_it() {
        let p = pool();
        let got = pick(&p, 0, &Rules::default());
        assert_eq!(got.resolved.as_deref(), Some("anthropic:claude-haiku-5-5"));
        let got = pick(&p, 0, &Rules { floor: 1, ..Rules::default() });
        assert_eq!(
            (got.route.as_deref(), got.resolved.as_deref()),
            (Some("balanced"), Some("anthropic:claude-sonnet-5-5"))
        );
        assert!(got.reasons[0].contains("balanced at least"), "{:?}", got.reasons);
    }

    #[test]
    fn vision_and_local_only_skip_models_and_say_why() {
        let mut p = pool();
        p.models.iter_mut().find(|m| m.id.ends_with("haiku-5-5")).unwrap().capabilities.retain(|c| c != "vision");
        let got = pick(&p, 0, &Rules { vision: true, ..Rules::default() });
        assert_eq!(got.resolved.as_deref(), Some("anthropic:claude-sonnet-5-5"));
        assert!(got.reasons.iter().any(|r| r.contains("can't read images")), "{:?}", got.reasons);

        let got = pick(&p, 1, &Rules { local_only: true, ..Rules::default() });
        assert_eq!(got.resolved.as_deref(), Some("ollama:qwen3:8b"), "{:?}", got.reasons);
        let none = pick(&p, 1, &Rules { local_only: true, vision: true, floor: 0 });
        assert_eq!(none.resolved, None);
    }

    #[test]
    fn an_unset_route_falls_back_with_a_warning() {
        let mut p = pool();
        p.routes.remove("fast");
        let got = pick(&p, 0, &Rules::default());
        assert_eq!(got.resolved.as_deref(), Some("anthropic:claude-sonnet-5-5"));
        assert!(got.warnings[0].contains("route:fast isn't set"), "{:?}", got.warnings);
        assert!(got.reasons.iter().any(|r| r.contains("used instead of route:fast")));
    }

    #[test]
    fn fallbacks_escalation_and_a_different_verifier() {
        let p = pool();
        let fb = fallback(&p, 1, &Rules::default(), Some("anthropic:claude-sonnet-5-5"));
        assert_eq!(fb, ["anthropic:claude-opus-5-5", "anthropic:claude-haiku-5-5"]);
        assert_eq!(escalate(0).to, "balanced");
        assert_eq!(escalate(2).to, "human");
        let (route, model, diff) = verifier(&p, false, false, Some("anthropic:claude-sonnet-5-5"));
        assert_eq!((route.as_str(), model.as_deref(), diff), ("balanced", Some("anthropic:claude-opus-5-5"), true));
        // No routes: the brick's own model, never an arbitrary one from the pool.
        let mut bare = pool();
        bare.routes.clear();
        let (_, model, diff) = verifier(&bare, true, false, Some("anthropic:claude-sonnet-5-5"));
        assert_eq!((model.as_deref(), diff), (Some("anthropic:claude-sonnet-5-5"), false));
    }
}
