//! The planner's clarifying questions for a request (pipeline.md §6.3):
//! `.nasaq/requests/REQ-NNNN/questions.yaml`. Each question has a default, the assumption the plan
//! uses when it isn't answered. Answering or skipping closes the file; the next run plans with the
//! answers and writes the skipped defaults into `project.assumptions`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use nasaq_mimar::MimarError;
use serde::{Deserialize, Serialize};

use crate::PlannerError;

/// Schema version of `questions.yaml`.
pub const QUESTIONS_SCHEMA: u32 = 1;

/// One question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Asked {
    /// `Q1`, `Q2`…
    pub id: String,
    pub text: String,
    /// What in the plan depends on the answer.
    #[serde(default)]
    pub why: String,
    /// The assumption used when it's skipped.
    pub default: String,
}

/// Where the questions are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waiting for answers.
    Asked,
    /// Answered or skipped; the planner can go on.
    Closed,
}

/// `questions.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Questions {
    pub questions: u32,
    pub request: String,
    pub mode: String,
    pub state: State,
    #[serde(default)]
    pub items: Vec<Asked>,
    /// Question id → answer.
    #[serde(default)]
    pub answers: BTreeMap<String, String>,
    /// Questions skipped (their defaults became assumptions).
    #[serde(default)]
    pub skipped: Vec<String>,
    pub asked_unix: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed_unix: Option<u64>,
}

impl Questions {
    /// The answers as lines for the planner's prompt.
    pub fn answer_lines(&self) -> Vec<String> {
        self.items
            .iter()
            .filter_map(|q| self.answers.get(&q.id).map(|a| format!("{}: {} → {}", q.id, q.text, a.trim())))
            .collect()
    }

    /// What goes into `project.assumptions`: each skipped question's default.
    pub fn assumptions(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|q| self.skipped.contains(&q.id))
            .map(|q| format!("{} (assumed; question skipped: {})", q.default.trim(), q.text.trim()))
            .collect()
    }
}

/// The file's path.
pub fn path(root: &Path, request: &str) -> PathBuf {
    root.join(".nasaq").join("requests").join(request).join("questions.yaml")
}

/// The questions of `request`, if it has any.
pub fn load(root: &Path, request: &str) -> Result<Option<Questions>, PlannerError> {
    let p = path(root, request);
    match std::fs::read_to_string(&p) {
        Ok(t) => {
            serde_yaml::from_str(&t).map(Some).map_err(|e| MimarError::Yaml { path: p, message: e.to_string() }.into())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(MimarError::Io { path: p, source: e }.into()),
    }
}

/// Writes `q`.
pub fn save(root: &Path, q: &Questions) -> Result<(), PlannerError> {
    let text = serde_yaml::to_string(q).map_err(|e| PlannerError::Input(e.to_string()))?;
    nasaq_storage::write_atomic(&path(root, &q.request), text.as_bytes()).map_err(MimarError::from)?;
    Ok(())
}

/// Which questions to skip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skip {
    All,
    These(Vec<String>),
}

/// Records `answers` and skips for `request`'s open questions and closes them. A question
/// neither answered nor listed counts as skipped.
pub fn answer(
    root: &Path,
    request: &str,
    answers: &BTreeMap<String, String>,
    skip: &Skip,
) -> Result<Questions, PlannerError> {
    let mut q =
        load(root, request)?.ok_or_else(|| PlannerError::Input(format!("{request} has no questions to answer")))?;
    if q.state == State::Closed {
        return Err(PlannerError::Input(format!("{request}'s questions are already answered")));
    }
    for id in answers.keys() {
        if !q.items.iter().any(|i| i.id.eq_ignore_ascii_case(id)) {
            return Err(PlannerError::Input(format!("{request} has no question {id}")));
        }
    }
    for item in &q.items {
        let given = answers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&item.id))
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty());
        let skipped = match skip {
            Skip::All => true,
            Skip::These(ids) => ids.iter().any(|i| i.eq_ignore_ascii_case(&item.id)),
        };
        match given {
            Some(a) if !skipped => {
                q.answers.insert(item.id.clone(), a.to_string());
            }
            _ => q.skipped.push(item.id.clone()),
        }
    }
    q.state = State::Closed;
    q.closed_unix = Some(nasaq_mimar::store::now_unix());
    save(root, &q)?;
    Ok(q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_skips_close_the_questions() {
        let d = tempfile::tempdir().unwrap();
        let q = Questions {
            questions: QUESTIONS_SCHEMA,
            request: "REQ-0001".into(),
            mode: "mujaz".into(),
            state: State::Asked,
            items: vec![
                Asked { id: "Q1".into(), text: "Which DB?".into(), why: "w".into(), default: "SQLite".into() },
                Asked { id: "Q2".into(), text: "Arabic too?".into(), why: "w".into(), default: "Yes".into() },
            ],
            answers: BTreeMap::new(),
            skipped: vec![],
            asked_unix: 1,
            closed_unix: None,
        };
        save(d.path(), &q).unwrap();
        let bad = answer(d.path(), "REQ-0001", &BTreeMap::from([("Q9".into(), "x".into())]), &Skip::These(vec![]));
        assert!(bad.is_err());
        let a = BTreeMap::from([("q1".to_string(), "Postgres".to_string())]);
        let q = answer(d.path(), "REQ-0001", &a, &Skip::These(vec![])).unwrap();
        assert_eq!(q.state, State::Closed);
        assert_eq!(q.answer_lines(), ["Q1: Which DB? → Postgres"]);
        assert_eq!(q.skipped, ["Q2"]);
        assert!(q.assumptions()[0].starts_with("Yes (assumed"));
        assert!(answer(d.path(), "REQ-0001", &a, &Skip::All).is_err(), "closed already");
    }
}
