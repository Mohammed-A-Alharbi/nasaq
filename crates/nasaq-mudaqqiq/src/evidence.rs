//! The evidence pack (execution.md §3.3): `.nasaq/evidence/<brick>/` holds `evidence.yaml` (the
//! latest attempt: commits, diff stats, check results, the review, the builder's report, models,
//! cost, timings, and every attempt's outcome), `diff.patch` and a readable `README.md`. It is
//! what a person reviews and what Reflection reads. Output and the patch pass through redaction.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{CheckResult, CompletionReport, FileStat, Review, VerifyError, secrets};

/// Schema version of `evidence.yaml`.
pub const EVIDENCE_SCHEMA: u32 = 1;
/// Most bytes of `diff.patch`.
pub const MAX_PATCH_BYTES: usize = 512 * 1024;

/// A commit on the brick's branch.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Commit {
    pub sha: String,
    pub message: String,
    pub unix: u64,
}

/// The brick's commits.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Commits {
    pub base: String,
    pub head: Option<String>,
    #[serde(default)]
    pub list: Vec<Commit>,
}

/// The diff, in numbers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DiffSummary {
    #[serde(default)]
    pub files: Vec<FileStat>,
    pub added: u32,
    pub removed: u32,
    /// `diff.patch`, relative to the pack.
    pub patch: String,
    pub truncated: bool,
}

/// What the builder's context pack held.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ContextSummary {
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub sources: Vec<String>,
    pub chars: usize,
    /// What was left out to fit.
    #[serde(default)]
    pub cut: Vec<String>,
    /// Files in the pack holding text written as instructions to an agent (marked as data).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flagged: Vec<String>,
}

/// The models used.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Models {
    pub builder: String,
    pub verifier: Option<String>,
    pub same_model: bool,
}

/// What the brick cost.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Cost {
    pub builder_usd: f64,
    pub verifier_usd: f64,
    pub total_usd: f64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// A call had no known price: the sums leave it out.
    pub unpriced: bool,
    /// The builder's prompt-cache use, from the calls whose provider reported it (`None`: none did).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<nasaq_domain::CacheUse>,
}

/// One entry of the attempt's security record: a denial, a person's decision, an injection or a
/// secret found in a tool's output (ADR 0027).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GuardRecord {
    pub attempt: u32,
    /// `denied`, `refused`, `approved`, `declined`, `injection` or `redacted` (`kind` in packs
    /// written before M11's container tier).
    #[serde(alias = "kind")]
    pub guard: String,
    #[serde(default)]
    pub tool: String,
    /// The call's path or command (redacted).
    #[serde(default)]
    pub subject: String,
    pub detail: String,
}

/// How long it took.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Timings {
    pub build_secs: u64,
    pub verify_secs: u64,
    pub review_secs: u64,
    pub started_unix: u64,
    pub finished_unix: u64,
}

/// One attempt's outcome.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AttemptOutcome {
    pub attempt: u32,
    /// `passed`, `failed` or `blocked`.
    pub outcome: String,
    pub reason: Option<String>,
    pub unix: u64,
}

/// `evidence.yaml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Evidence {
    /// Schema version, [`EVIDENCE_SCHEMA`].
    pub evidence: u32,
    pub brick: String,
    pub run: String,
    pub attempt: u32,
    /// `passed`, `failed` or `blocked`.
    pub outcome: String,
    pub commits: Commits,
    pub diff: DiffSummary,
    #[serde(default)]
    pub checks: Vec<CheckResult>,
    pub review: Option<Review>,
    pub report: Option<CompletionReport>,
    pub context: ContextSummary,
    pub models: Models,
    pub cost: Cost,
    pub timings: Timings,
    #[serde(default)]
    pub attempts: Vec<AttemptOutcome>,
    /// What the guard did in every attempt of this run: nothing an agent was refused goes unrecorded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guard: Vec<GuardRecord>,
    /// Where the attempt ran: host or container tier, egress, secrets by name (ADR 0028).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolation: Option<serde_json::Value>,
    pub created_unix: u64,
}

/// `.nasaq/evidence/<brick>/` in the project at `root`, or its live copy once a delivery committed it.
pub fn dir(root: &Path, brick: &str) -> PathBuf {
    nasaq_storage::record(root, &format!(".nasaq/evidence/{brick}"))
}

/// The pack's path as the protocol shows it.
pub fn rel(brick: &str) -> String {
    format!(".nasaq/evidence/{brick}/")
}

/// The brick's pack, if there is one.
pub fn load(root: &Path, brick: &str) -> Option<Evidence> {
    let text = std::fs::read_to_string(dir(root, brick).join("evidence.yaml")).ok()?;
    serde_yaml::from_str(&text).ok()
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), VerifyError> {
    nasaq_storage::write_atomic(path, bytes).map_err(VerifyError::from)
}

/// Writes the pack: `evidence.yaml`, `diff.patch` (redacted, cut at [`MAX_PATCH_BYTES`]) and
/// `README.md`. Earlier attempts' outcomes are kept from the pack already there.
pub fn save(root: &Path, mut ev: Evidence, patch: &str) -> Result<Evidence, VerifyError> {
    let d = dir(root, &ev.brick);
    let mut patch = secrets::redact(patch);
    let truncated = patch.len() > MAX_PATCH_BYTES;
    if truncated {
        let mut cut = MAX_PATCH_BYTES;
        while !patch.is_char_boundary(cut) {
            cut -= 1;
        }
        patch.truncate(cut);
        patch.push_str("\n[cut: the diff is longer]\n");
    }
    ev.evidence = EVIDENCE_SCHEMA;
    ev.diff.patch = "diff.patch".into();
    ev.diff.truncated = truncated;
    if let Some(old) = load(root, &ev.brick).filter(|o| o.run == ev.run) {
        let mut attempts: Vec<AttemptOutcome> =
            old.attempts.into_iter().filter(|a| !ev.attempts.iter().any(|b| b.attempt == a.attempt)).collect();
        attempts.append(&mut ev.attempts);
        attempts.sort_by_key(|a| a.attempt);
        ev.attempts = attempts;
        let mut guard: Vec<GuardRecord> =
            old.guard.into_iter().filter(|g| !ev.guard.iter().any(|n| n.attempt == g.attempt)).collect();
        guard.append(&mut ev.guard);
        guard.sort_by_key(|g| g.attempt);
        ev.guard = guard;
    }
    for c in &mut ev.checks {
        c.output_tail = secrets::redact(&c.output_tail);
    }
    write(&d.join("diff.patch"), patch.as_bytes())?;
    let yaml = serde_yaml::to_string(&ev).map_err(|e| VerifyError::Write {
        path: d.join("evidence.yaml").display().to_string(),
        message: e.to_string(),
    })?;
    write(&d.join("evidence.yaml"), yaml.as_bytes())?;
    write(&d.join("README.md"), readme(&ev).as_bytes())?;
    Ok(ev)
}

/// The pack for people.
pub fn readme(ev: &Evidence) -> String {
    let mut s = format!("# Evidence: brick {}\n\n", ev.brick);
    s.push_str(&format!(
        "Run `{}`, attempt {}: **{}**.\n\n| | |\n|---|---|\n| Builder | `{}` |\n| Reviewer | `{}`{} |\n| Commits | `{}` → `{}` |\n| Diff | {} files, +{} −{} |\n| Cost | ${:.4}{} |\n| Time | build {}s, verify {}s, review {}s |\n\n",
        ev.run,
        ev.attempt,
        ev.outcome,
        ev.models.builder,
        ev.models.verifier.as_deref().unwrap_or("none"),
        if ev.models.same_model { " (same model: a person reviews)" } else { "" },
        short(&ev.commits.base),
        ev.commits.head.as_deref().map(short).unwrap_or("none"),
        ev.diff.files.len(),
        ev.diff.added,
        ev.diff.removed,
        ev.cost.total_usd,
        if ev.cost.unpriced { " (some calls unpriced)" } else { "" },
        ev.timings.build_secs,
        ev.timings.verify_secs,
        ev.timings.review_secs,
    ));
    s.push_str("## Checks\n\n");
    for c in &ev.checks {
        let mark = if c.ok {
            "pass"
        } else if c.fails() {
            "FAIL"
        } else {
            "warn"
        };
        s.push_str(&format!("- **{mark}** `{}` {}", c.id, c.text));
        if let Some(cmd) = &c.command {
            s.push_str(&format!(" (`{cmd}`, {} ms)", c.ms));
        }
        s.push('\n');
        for f in &c.findings {
            s.push_str(&format!(
                "  - `{}`{} {}: {}\n",
                f.path,
                f.line.map(|l| format!(":{l}")).unwrap_or_default(),
                f.rule,
                f.message
            ));
        }
    }
    if !ev.guard.is_empty() {
        s.push_str("\n## Guard\n\n");
        for g in &ev.guard {
            s.push_str(&format!("- attempt {} **{}** `{}` {}: {}\n", g.attempt, g.guard, g.tool, g.subject, g.detail));
        }
    }
    if let Some(r) = &ev.review {
        s.push_str("\n## Review\n\n");
        match &r.skipped {
            Some(why) => s.push_str(&format!("Skipped: {why}\n")),
            None => {
                s.push_str(&format!("Verdict: **{}**\n\n", r.verdict));
                for a in &r.acceptance {
                    s.push_str(&format!("- Item {}: {} ({})\n", a.item, a.verdict, a.evidence));
                }
                for x in &r.reasons {
                    s.push_str(&format!("- {x}\n"));
                }
                if r.false_fix.suspected {
                    s.push_str(&format!("- False fix suspected: {}\n", r.false_fix.why));
                }
            }
        }
    }
    if let Some(r) = &ev.report {
        s.push_str(&format!("\n## The builder's report\n\n{}\n", r.summary));
        for c in &r.changes {
            s.push_str(&format!("- `{}`: {}\n", c.path, c.why));
        }
    }
    s.push_str("\n## Files\n\n");
    for f in &ev.diff.files {
        s.push_str(&format!("- `{}` ({:?}, +{} −{})\n", f.path, f.status, f.added, f.removed));
    }
    s
}

fn short(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_record_is_written_as_guard_and_read_from_older_packs_kind() {
        let old: GuardRecord =
            serde_yaml::from_str("attempt: 1\nkind: declined\ntool: shell_run\nsubject: rm\ndetail: x\n").unwrap();
        assert_eq!(old.guard, "declined");
        let v = serde_json::to_value(&old).unwrap();
        assert_eq!((v["guard"].as_str(), v.get("kind")), (Some("declined"), None));
    }

    #[test]
    fn a_pack_is_written_redacted_and_keeps_earlier_attempts() {
        let dir = tempfile::tempdir().unwrap();
        let ev = Evidence {
            brick: "1.1.1.1".into(),
            run: "RUN-0001".into(),
            attempt: 1,
            outcome: "failed".into(),
            attempts: vec![AttemptOutcome { attempt: 1, outcome: "failed".into(), reason: Some("x".into()), unix: 1 }],
            ..Evidence::default()
        };
        save(dir.path(), ev.clone(), "+key = \"sk-ant-api03-abcdefghijklmnopqrstuvwxyz\"").unwrap();
        let patch = std::fs::read_to_string(super::dir(dir.path(), "1.1.1.1").join("diff.patch")).unwrap();
        assert!(!patch.contains("abcdefghij"));
        let second = Evidence {
            attempt: 2,
            outcome: "passed".into(),
            attempts: vec![AttemptOutcome { attempt: 2, outcome: "passed".into(), reason: None, unix: 2 }],
            ..ev
        };
        let saved = save(dir.path(), second, "").unwrap();
        assert_eq!(saved.attempts.iter().map(|a| a.attempt).collect::<Vec<_>>(), [1, 2]);
        let back = load(dir.path(), "1.1.1.1").unwrap();
        assert_eq!((back.evidence, back.outcome.as_str()), (EVIDENCE_SCHEMA, "passed"));
        assert!(
            std::fs::read_to_string(super::dir(dir.path(), "1.1.1.1").join("README.md")).unwrap().contains("passed")
        );
    }
}
