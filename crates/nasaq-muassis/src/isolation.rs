//! The isolation tier (pipeline.md §8.4): host by default; the project or the plan can raise it to
//! container; only a person can lower it, and only knowingly (`confirm`). NASAQ never downgrades
//! isolation on its own, not even when Docker is missing.

use std::path::Path;

use nasaq_domain::NewEvent;
use serde_json::json;
use toml_edit::{DocumentMut, value};

use crate::EnvError;
use crate::desired::Desired;
use crate::model::{Isolation, IsolationChoice, TierSource};

/// The project's own setting (`.nasaq/project.toml` `isolation`).
pub fn project_tier(root: &Path) -> Isolation {
    nasaq_assign::Settings::load(root, None).isolation
}

/// The tier in force: a person's choice in `env.toml` wins; otherwise the highest of the
/// project's setting, `env.toml` and the MIMAR+ requirement.
pub fn effective(root: &Path, desired: &Desired, required: Option<Isolation>) -> IsolationChoice {
    if desired.isolation.source.as_deref() == Some("user")
        && let Some(tier) = desired.isolation.tier
    {
        let by = desired.isolation.by.clone().unwrap_or_else(|| "a person".into());
        return IsolationChoice { tier, source: TierSource::User, reason: format!("chosen by {by}") };
    }
    let project = project_tier(root);
    let planned = required.unwrap_or_default().max(desired.isolation.tier.unwrap_or_default());
    if planned > project {
        return IsolationChoice {
            tier: planned,
            source: TierSource::Plan,
            reason: "the plan needs it (MIMAR+ requirements raised the tier)".into(),
        };
    }
    if project == Isolation::Container {
        return IsolationChoice { tier: project, source: TierSource::Project, reason: "the project's setting".into() };
    }
    IsolationChoice { tier: Isolation::Host, source: TierSource::Default, reason: "the default".into() }
}

/// `host` or `container`.
pub fn name(t: Isolation) -> &'static str {
    match t {
        Isolation::Host => "host",
        Isolation::Container => "container",
    }
}

/// Sets the project's tier to `tier` for `by`. Lowering it below what the MIMAR+ requires needs
/// `confirm`. Writes `.nasaq/project.toml` `isolation` and `env.toml` `[isolation]`; returns the
/// tier before.
pub fn set(
    root: &Path,
    tier: Isolation,
    confirm: bool,
    by: &str,
    log: &dyn Fn(NewEvent),
) -> Result<Isolation, EnvError> {
    let required = nasaq_assign::AssignStore::new(root).current()?.map(|p| p.requirements.isolation);
    let desired = Desired::read(root)?.unwrap_or_default();
    let from = effective(root, &desired, required).tier;
    if tier < required.unwrap_or_default() && !confirm {
        return Err(EnvError::NotAllowed(format!(
            "the plan needs the {} tier; lowering it to {} must be confirmed (`confirm: true`, `--confirm`): NASAQ never lowers isolation on its own",
            name(required.unwrap_or_default()),
            name(tier)
        )));
    }
    let path = root.join(".nasaq").join("project.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(EnvError::Io { path, source: e }),
    };
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| EnvError::Parse { path: path.clone(), message: e.to_string() })?;
    doc["isolation"] = value(name(tier));
    nasaq_storage::write_atomic(&path, doc.to_string().as_bytes())?;
    crate::desired::set_isolation(root, tier, by)?;
    log(NewEvent::new("env.isolation_changed").payload(json!({ "from": name(from), "to": name(tier), "by": by })));
    Ok(from)
}
