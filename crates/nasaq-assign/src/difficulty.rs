//! Difficulty per brick, 1–10 (pipeline.md §7.2), from the brick's own fields and how many bricks
//! depend on it. Each factor is recorded so the score can be explained and compared.

use nasaq_mimar::{BrickKind, Confidence, Node, Risk};

use crate::model::{Difficulty, Factors};

/// A touch-set entry with a wildcard counts as this many files.
const GLOB_FILES: usize = 3;

/// How many files a touch set may name.
pub fn touch_size(touches: &[String]) -> usize {
    touches.iter().map(|t| if t.contains(['*', '?', '[', '{']) || t.ends_with('/') { GLOB_FILES } else { 1 }).sum()
}

/// The factors of `brick`, which `dependents` other active bricks depend on.
pub fn factors(brick: &Node, dependents: usize) -> Factors {
    let kind = brick.kind.unwrap_or(BrickKind::Code);
    let turns = brick.estimate.as_ref().map(|e| e.ai_turns).unwrap_or(0);
    let confidence = brick.estimate.as_ref().map(|e| e.confidence);
    let ctx = brick.context.clone().unwrap_or_default();

    let mut reasoning: u8 = match kind {
        BrickKind::Doc | BrickKind::Review => 0,
        BrickKind::Design | BrickKind::Spike => 2,
        _ => 1,
    };
    if turns >= 40 {
        reasoning += 1;
    }

    let size = touch_size(&brick.touches);
    let mut blast: u8 = match size {
        0..=1 => 0,
        2..=4 => 1,
        _ => 2,
    };
    if dependents >= 3 || !ctx.contracts.is_empty() {
        blast += 1;
    }

    let pack = ctx.files.len() + ctx.sources.len() + ctx.contracts.len();
    let context = u8::from(pack >= 5 || brick.depends_on.len() >= 3);
    let novelty = u8::from(matches!(kind, BrickKind::Spike | BrickKind::Design) || confidence == Some(Confidence::Low));
    let risk = match brick.risk.unwrap_or(Risk::Medium) {
        Risk::Low => 0,
        Risk::Medium => 1,
        Risk::High => 2,
        Risk::Critical => 3,
    };
    let verification = u8::from(
        brick.acceptance.is_empty()
            || brick.acceptance.iter().any(|a| a.check.as_deref().is_none_or(|c| c.trim().is_empty())),
    );
    Factors { reasoning: reasoning.min(2), blast: blast.min(2), context, novelty, risk, verification }
}

/// The computed score: 1 + the factors' sum, at most 10.
pub fn base(f: &Factors) -> u8 {
    (1 + f.sum()).clamp(1, 10)
}

/// The difficulty of `brick` before any review.
pub fn score(brick: &Node, dependents: usize) -> Difficulty {
    let f = factors(brick, dependents);
    let b = base(&f);
    Difficulty { score: b, base: b, factors: f, adjusted: None }
}

/// The route index (into [`crate::model::TIERS`]) for a score: 1–3 fast, 4–6 balanced, 7–10 smart.
pub fn tier(score: u8) -> usize {
    match score {
        0..=3 => 0,
        4..=6 => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::brick;

    #[test]
    fn a_small_documented_change_is_easy_and_a_risky_design_is_hard() {
        let mut doc = brick("1.1.1.1", &["README.md"]);
        doc.kind = Some(BrickKind::Doc);
        doc.risk = Some(Risk::Low);
        let d = score(&doc, 0);
        assert_eq!((d.base, d.factors), (1, Factors::default()));
        assert_eq!(tier(d.score), 0);

        let mut hard = brick("1.1.1.2", &["src/**", "api/openapi.yaml"]);
        hard.kind = Some(BrickKind::Design);
        hard.risk = Some(Risk::Critical);
        hard.acceptance[0].check = None;
        hard.context.as_mut().unwrap().contracts = vec!["api/openapi.yaml".into()];
        hard.estimate.as_mut().unwrap().ai_turns = 60;
        let d = score(&hard, 4);
        assert_eq!(d.factors, Factors { reasoning: 2, blast: 2, context: 0, novelty: 1, risk: 3, verification: 1 });
        assert_eq!((d.base, tier(d.score)), (10, 2));
    }

    #[test]
    fn touch_sets_with_globs_count_as_several_files_and_dependents_widen_the_blast() {
        assert_eq!(touch_size(&["a.rs".into(), "tests/**".into()]), 4);
        let b = brick("1.1.1.1", &["a.rs"]);
        assert_eq!(factors(&b, 0).blast, 0);
        assert_eq!(factors(&b, 3).blast, 1);
        let mut many = brick("1.1.1.1", &["a.rs"]);
        many.depends_on = vec!["1".into(), "2".into(), "3".into()];
        assert_eq!(factors(&many, 0).context, 1);
    }

    #[test]
    fn tiers_follow_the_table() {
        let t: Vec<usize> = (1..=10).map(tier).collect();
        assert_eq!(t, [0, 0, 0, 1, 1, 1, 2, 2, 2, 2]);
    }
}
