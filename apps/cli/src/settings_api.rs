//! Settings in two layers for front ends: the user's **defaults** for every project, and what one
//! **project** sets for itself. A project setting that isn't set inherits the default.
//!
//! | Setting | Default lives in | Project lives in |
//! |---|---|---|
//! | `mode` (start mode) | `<config dir>/policy.toml` `[defaults] mode` | `.nasaq/policy.toml` `[defaults] mode` |
//! | `inherit_rules` | — | `.nasaq/policy.toml` `[defaults] inherit` |
//! | `provider` | `config.json` `default_provider` | `.nasaq/project.toml` `[defaults] provider` |
//! | `model` | the default provider's `default_model` | `.nasaq/project.toml` `[defaults] model` |
//! | `notify` (OS notifications, ADR 0028) | `config.json` `notify` | `.nasaq/project.toml` `[defaults] notify` |
//! | `sound` (interface sounds, ADR 0031) | `config.json` `sound` | `.nasaq/project.toml` `[defaults] sound` |
//!
//! Role and route models have the same two layers through `set_role` / `set_route`. Files are
//! edited in place, so comments and the rest of each file stay as they were.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use nasaq_domain::{NewEvent, Value};
use nasaq_policy::Policy;
use serde_json::json;

use crate::config::{Config, defaults_file};
use crate::store;

/// Where a setting is changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The user's defaults, for every project.
    Default,
    /// This project only.
    Project,
}

impl Scope {
    /// From the protocol's `scope`: `default` (also `global`) or `project`.
    pub fn parse(s: Option<&str>) -> Result<Self> {
        match s.unwrap_or("project") {
            "default" | "global" => Ok(Self::Default),
            "project" => Ok(Self::Project),
            other => bail!("unknown scope `{other}` (default or project)"),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Project => "project",
        }
    }
}

const MODES: [&str; 4] = ["plan", "ask", "auto", "bypass"];

/// The `sound` setting's choices.
const SOUND_CHOICES: [&str; 2] = ["on", "off"];

fn project_toml(root: &Path) -> PathBuf {
    root.join(".nasaq").join("project.toml")
}

fn project_policy(root: &Path) -> PathBuf {
    root.join(".nasaq").join("policy.toml")
}

/// `[defaults] key` in a TOML file, as text.
fn read_key(path: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let doc: toml::Table = toml::from_str(&text).ok()?;
    match doc.get("defaults")?.get(key)? {
        toml::Value::String(s) => Some(s.clone()),
        other => Some(other.to_string()),
    }
}

/// The provider and model a project starts with, when its `project.toml` sets them.
pub fn project_defaults(root: &Path) -> (Option<String>, Option<String>) {
    let p = project_toml(root);
    (read_key(&p, "provider"), read_key(&p, "model"))
}

/// The provider and model a session starts with: flags first, then the project's own choice, then
/// (`None`) the defaults. An explicit `--provider` drops the project's model, which belongs to the
/// project's provider.
pub fn pick(
    provider: Option<&str>,
    model: Option<String>,
    project: (Option<String>, Option<String>),
) -> (Option<String>, Option<String>) {
    let (project_provider, project_model) = project;
    match provider {
        Some(p) => (Some(p.to_string()), model),
        None => (project_provider, model.or(project_model)),
    }
}

/// Sets or removes `[defaults] key` in `path`, keeping everything else; `check` sees the new text
/// before it's written. A missing file starts from `header`.
fn edit_key(
    path: &Path,
    header: &str,
    key: &str,
    value: Option<toml_edit::Value>,
    check: impl Fn(&str) -> Result<()>,
) -> Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if value.is_none() {
                return Ok(());
            }
            header.to_string()
        }
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let mut doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("reading {}", path.display()))?;
    match value {
        Some(v) => {
            let table = doc
                .entry("defaults")
                .or_insert(toml_edit::table())
                .as_table_mut()
                .ok_or_else(|| anyhow!("`defaults` in {} isn't a table", path.display()))?;
            table[key] = toml_edit::Item::Value(v);
        }
        None => {
            if let Some(t) = doc.get_mut("defaults").and_then(|t| t.as_table_mut()) {
                t.remove(key);
            }
        }
    }
    let out = doc.to_string();
    check(&out)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    }
    nasaq_storage::write_atomic(path, out.as_bytes()).with_context(|| format!("couldn't write {}", path.display()))
}

/// The `notify` setting in force for `root`: the project's `[defaults] notify`, else yours; `None`
/// (on) when neither is set.
pub fn notify_setting(root: &Path) -> Option<String> {
    read_key(&project_toml(root), "notify").or_else(|| Config::load().ok()?.notify)
}

/// Whether sounds are on for `project` (its `[defaults] sound`) and `user` (`config.json`
/// `sound`): the project's wins, then yours, else on. `NASAQ_SOUND=off` is checked by the player.
pub fn sound_on(project: Option<&str>, user: Option<&str>) -> bool {
    project.or(user).is_none_or(|v| v.trim().eq_ignore_ascii_case("on"))
}

/// The `sound` setting in force for `root`: `on` or `off`.
pub fn sound_setting(root: &Path) -> &'static str {
    let user = Config::load().ok().and_then(|c| c.sound);
    if sound_on(read_key(&project_toml(root), "sound").as_deref(), user.as_deref()) { "on" } else { "off" }
}

/// Plays sound `name` through `player` when the `sound` setting for `root` is on.
pub fn play_sound(player: &nasaq_platform::sound::Player, root: &Path, name: &str) -> nasaq_platform::sound::Played {
    if nasaq_platform::sound::off_by_env() || (nasaq_platform::sound::known(name) && sound_setting(root) == "off") {
        return nasaq_platform::sound::Played::Off;
    }
    player.play(name)
}

/// The engine's `sound` command: plays `name` for the project at `root` when the setting allows
/// → `{"type":"sound","name","result":"played"|"off"|"unavailable","reason"}`; an unknown name
/// is an error.
pub fn sound_cmd(player: &nasaq_platform::sound::Player, root: &Path, name: &str) -> Result<Value> {
    use nasaq_platform::sound;
    if !sound::known(name) {
        bail!("unknown sound `{name}` ({})", sound::NAMES.join(", "));
    }
    let played = play_sound(player, root, name);
    let reason = match &played {
        sound::Played::Played => None,
        sound::Played::Unavailable(why) => Some(why.clone()),
        sound::Played::Off if sound::off_by_env() => Some("NASAQ_SOUND=off".to_string()),
        sound::Played::Off if sound_setting(root) == "off" => Some("the sound setting is off".to_string()),
        sound::Played::Off => Some("it played less than 300 ms ago".to_string()),
    };
    Ok(json!({ "type": "sound", "name": name, "result": played.name(), "reason": reason }))
}

/// The project's `[budget] ai_cost_usd_cap`, if set.
fn project_cap(root: &Path) -> Option<f64> {
    let doc: toml::Table = toml::from_str(&std::fs::read_to_string(project_toml(root)).ok()?).ok()?;
    let v = doc.get("budget")?.get("ai_cost_usd_cap")?;
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

/// Sets or removes `[budget] ai_cost_usd_cap` in the project file, keeping everything else.
fn edit_budget_cap(path: &Path, value: Option<f64>) -> Result<()> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut doc: toml_edit::DocumentMut = text.parse().with_context(|| format!("reading {}", path.display()))?;
    match value {
        Some(v) => {
            let t = doc
                .entry("budget")
                .or_insert(toml_edit::table())
                .as_table_mut()
                .ok_or_else(|| anyhow!("`budget` in {} isn't a table", path.display()))?;
            t["ai_cost_usd_cap"] = toml_edit::value(v);
        }
        None => {
            if let Some(t) = doc.get_mut("budget").and_then(|t| t.as_table_mut()) {
                t.remove("ai_cost_usd_cap");
            }
        }
    }
    nasaq_storage::write_atomic(path, doc.to_string().as_bytes())
        .with_context(|| format!("couldn't write {}", path.display()))
}

fn check_policy(text: &str) -> Result<()> {
    Policy::from_toml(text, None).map(|_| ()).map_err(|e| anyhow!("{e}"))
}

fn require_project(root: &Path) -> Result<()> {
    if !project_toml(root).is_file() {
        bail!("this folder isn't a project yet: add it as a project first, or change the default instead");
    }
    Ok(())
}

/// `settings`: each setting's default, this project's value (or `null`: inherits) and the value
/// in force.
pub fn get(root: &Path) -> Result<Value> {
    let cfg = Config::load()?;
    let user_policy = defaults_file("policy.toml")?;
    let mode_default = read_key(&user_policy, "mode");
    let mode_project = read_key(&project_policy(root), "mode");
    let (mode_effective, mode_error) = match Policy::load_layered(Some(&user_policy), root, None) {
        Ok(p) => (Some(p.mode().name().to_string()), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let inherit = read_key(&project_policy(root), "inherit").as_deref() != Some("false");

    let provider_default = cfg.default_provider.clone().or_else(|| cfg.providers.first().map(|p| p.name.clone()));
    let (provider_project, model_project) = project_defaults(root);
    let provider_effective = provider_project.clone().or(provider_default.clone());
    let model_of = |name: Option<&String>| name.and_then(|n| cfg.find(n)).and_then(|p| p.default_model.clone());
    let model_default = model_of(provider_default.as_ref());
    let model_effective = model_project.clone().or_else(|| model_of(provider_effective.as_ref()));
    let providers: Vec<&str> = cfg.providers.iter().map(|p| p.name.as_str()).collect();
    let capability_items = crate::capabilities::settings_items(root, &cfg);

    let mut out = json!({
        "type": "settings",
        "project": project_toml(root).is_file(),
        "items": [
            { "key": "mode", "default": mode_default, "project": mode_project, "effective": mode_effective,
              "error": mode_error, "choices": MODES },
            { "key": "inherit_rules", "default": true, "project": inherit, "effective": inherit },
            { "key": "provider", "default": provider_default, "project": provider_project,
              "effective": provider_effective, "choices": providers },
            { "key": "model", "default": model_default, "project": model_project, "effective": model_effective },
            { "key": "budget_cap", "default": cfg.budget_cap_usd, "project": project_cap(root),
              "effective": project_cap(root).or(cfg.budget_cap_usd) },
            { "key": "notify", "default": cfg.notify.clone().unwrap_or_else(|| "on".into()),
              "project": read_key(&project_toml(root), "notify"),
              "effective": notify_setting(root).unwrap_or_else(|| "on".into()),
              "choices": notify_choices(),
              "os": nasaq_platform::notify::availability().0, "os_reason": nasaq_platform::notify::availability().1 },
            { "key": "sound", "default": cfg.sound.clone().unwrap_or_else(|| "on".into()),
              "project": read_key(&project_toml(root), "sound"),
              "effective": sound_setting(root), "choices": SOUND_CHOICES,
              "os": nasaq_platform::sound::availability().0, "os_reason": nasaq_platform::sound::availability().1 },
        ],
        "files": {
            "default_policy": user_policy, "default_instructions": defaults_file("NASAQ.md")?,
            "project_policy": project_policy(root), "project": project_toml(root),
        },
    });
    if let Some(items) = out["items"].as_array_mut() {
        items.extend(capability_items);
    }
    Ok(out)
}

/// Changes one setting; `None` removes it (a project setting then inherits the default).
/// Returns the previous value.
pub fn set(root: &Path, key: &str, scope: Scope, value: Option<&str>) -> Result<Option<String>> {
    let value = value.map(str::trim).filter(|v| !v.is_empty());
    let before = match (key, scope) {
        (k, _) if crate::capabilities::is_setting(k) => {
            crate::capabilities::set_setting(root, k, scope == Scope::Project, value)?
        }
        ("mode", _) => {
            if let Some(v) = value
                && !MODES.contains(&v)
            {
                bail!("unknown mode `{v}` (plan, ask, auto or bypass)");
            }
            let (path, header) = match scope {
                Scope::Default => (
                    defaults_file("policy.toml")?,
                    "# Your permission rules for every project. Each project's .nasaq/policy.toml adds to these.\n",
                ),
                Scope::Project => (project_policy(root), "# Permission rules for this project.\n"),
            };
            let before = read_key(&path, "mode");
            edit_key(&path, header, "mode", value.map(Into::into), check_policy)?;
            before
        }
        ("inherit_rules", Scope::Project) => {
            let v = match value {
                None | Some("true") => None,
                Some("false") => Some(false.into()),
                Some(o) => bail!("`inherit_rules` is true or false, not `{o}`"),
            };
            let path = project_policy(root);
            let before = read_key(&path, "inherit");
            edit_key(&path, "# Permission rules for this project.\n", "inherit", v, check_policy)?;
            before
        }
        ("provider", Scope::Default) => {
            let v = value.ok_or_else(|| anyhow!("the default provider can't be empty"))?;
            let mut cfg = Config::load()?;
            let name = cfg.find(v).map(|p| p.name.clone()).ok_or_else(|| anyhow!("no provider named `{v}`"))?;
            let before = cfg.default_provider.replace(name);
            cfg.save()?;
            before
        }
        ("model", Scope::Default) => {
            let v = value.ok_or_else(|| anyhow!("the default model can't be empty"))?;
            let mut cfg = Config::load()?;
            let name = cfg
                .default_provider
                .clone()
                .or_else(|| cfg.providers.first().map(|p| p.name.clone()))
                .ok_or_else(|| anyhow!("connect a provider first"))?;
            let p = cfg.find_mut(&name).ok_or_else(|| anyhow!("no provider named `{name}`"))?;
            let before = p.default_model.replace(v.to_string());
            cfg.save()?;
            before
        }
        ("provider" | "model", Scope::Project) => {
            require_project(root)?;
            if key == "provider"
                && let Some(v) = value
                && Config::load()?.find(v).is_none()
            {
                bail!("no provider named `{v}`");
            }
            let path = project_toml(root);
            let before = read_key(&path, key);
            edit_key(&path, "", key, value.map(Into::into), |t| {
                toml::from_str::<toml::Table>(t).map(|_| ()).map_err(|e| anyhow!("{e}"))
            })?;
            before
        }
        ("budget_cap", _) => {
            let v = value
                .map(|v| {
                    v.trim_start_matches('$')
                        .parse::<f64>()
                        .ok()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                        .ok_or_else(|| anyhow!("`budget_cap` is an amount in USD, such as 20"))
                })
                .transpose()?;
            match scope {
                Scope::Default => {
                    let mut cfg = Config::load()?;
                    let before = std::mem::replace(&mut cfg.budget_cap_usd, v);
                    cfg.save()?;
                    before.map(|b| b.to_string())
                }
                Scope::Project => {
                    require_project(root)?;
                    let before = project_cap(root).map(|b| b.to_string());
                    edit_budget_cap(&project_toml(root), v)?;
                    before
                }
            }
        }
        ("notify", _) => {
            if let Some(v) = value
                && !nasaq_banna::notice::valid(v)
            {
                bail!("`notify` is on, off, or kinds separated by commas ({})", nasaq_banna::notice::KINDS.join(", "));
            }
            let v = value.map(|v| v.trim().to_ascii_lowercase().replace(' ', ""));
            match scope {
                Scope::Default => {
                    let mut cfg = Config::load()?;
                    let before = std::mem::replace(&mut cfg.notify, v);
                    cfg.save()?;
                    before
                }
                Scope::Project => {
                    require_project(root)?;
                    let path = project_toml(root);
                    let before = read_key(&path, "notify");
                    edit_key(&path, "", "notify", v.map(Into::into), |t| {
                        toml::from_str::<toml::Table>(t).map(|_| ()).map_err(|e| anyhow!("{e}"))
                    })?;
                    before
                }
            }
        }
        ("sound", _) => {
            let v = value.map(str::to_ascii_lowercase);
            if let Some(v) = &v
                && !SOUND_CHOICES.contains(&v.as_str())
            {
                bail!("`sound` is on or off, not `{v}`");
            }
            match scope {
                Scope::Default => {
                    let mut cfg = Config::load()?;
                    let before = std::mem::replace(&mut cfg.sound, v);
                    cfg.save()?;
                    before
                }
                Scope::Project => {
                    require_project(root)?;
                    let path = project_toml(root);
                    let before = read_key(&path, "sound");
                    edit_key(&path, "", "sound", v.map(Into::into), |t| {
                        toml::from_str::<toml::Table>(t).map(|_| ()).map_err(|e| anyhow!("{e}"))
                    })?;
                    before
                }
            }
        }
        ("inherit_rules", Scope::Default) => bail!("`inherit_rules` is a project setting"),
        (other, _) => bail!(
            "unknown setting `{other}` (mode, inherit_rules, provider, model, budget_cap, notify, sound, cloud, \
             pin.<capability> or model.<text|vision|image|embed>)"
        ),
    };
    if let Ok(log) = store::events(root) {
        let _ = log.append(NewEvent::new("setting.changed").payload(json!({
            "key": key, "scope": scope.name(), "from": before, "to": value,
        })));
    }
    Ok(before)
}

/// `notify`'s choices: on, off, then each kind.
fn notify_choices() -> Vec<&'static str> {
    let mut c = vec!["on", "off"];
    c.extend(nasaq_banna::notice::KINDS);
    c
}

/// Removes a connected provider and deletes its key from the keychain.
pub fn remove_provider(name: &str) -> Result<()> {
    let mut cfg = Config::load()?;
    let idx = cfg
        .providers
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| anyhow!("no provider named `{name}`"))?;
    let p = cfg.providers.remove(idx);
    if let Some(s) = &p.secret {
        s.delete()?;
    }
    if cfg.default_provider.as_deref() == Some(p.name.as_str()) {
        cfg.default_provider = cfg.providers.first().map(|p| p.name.clone());
    }
    cfg.save()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_a_key_keeps_comments_and_removing_it_inherits() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join(".nasaq/policy.toml");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "# my rules\n[defaults]\nmode = \"ask\" # start here\n\n[[allow]]\ntool = \"shell.run\"\nmatch = [\"npm test*\"]\n")
            .unwrap();
        edit_key(&path, "", "mode", Some("plan".into()), check_policy).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# my rules\n"), "{text}");
        assert!(text.contains("mode = \"plan\""), "{text}");
        assert!(text.contains("match = [\"npm test*\"]"), "{text}");
        assert_eq!(read_key(&path, "mode").as_deref(), Some("plan"));
        edit_key(&path, "", "mode", None, check_policy).unwrap();
        assert_eq!(read_key(&path, "mode"), None);
        assert!(std::fs::read_to_string(&path).unwrap().contains("npm test*"));
    }

    #[test]
    fn a_change_that_breaks_the_file_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("policy.toml");
        let err = edit_key(&path, "", "mode", Some("sometimes".into()), check_policy).unwrap_err();
        assert!(err.to_string().contains("sometimes") || err.to_string().contains("mode"), "{err}");
        assert!(!path.exists(), "nothing written");
        edit_key(&path, "", "mode", None, check_policy).unwrap();
        assert!(!path.exists(), "removing from a missing file writes nothing");
    }

    #[test]
    fn flags_beat_the_project_and_the_project_beats_the_defaults() {
        let project = || (Some("openrouter".to_string()), Some("deepseek/v4".to_string()));
        assert_eq!(pick(None, None, project()), project());
        assert_eq!(pick(None, Some("m".into()), project()), (Some("openrouter".into()), Some("m".into())));
        assert_eq!(pick(Some("anthropic"), None, project()), (Some("anthropic".into()), None), "project model dropped");
        assert_eq!(pick(None, None, (None, None)), (None, None), "defaults decide");
    }

    #[test]
    fn notify_is_on_off_or_kinds() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        let path = project_toml(d.path());
        std::fs::write(&path, "# my project\n").unwrap();
        edit_key(&path, "", "notify", Some("review,delivery".into()), |_| Ok(())).unwrap();
        assert_eq!(read_key(&path, "notify").as_deref(), Some("review,delivery"));
        assert!(std::fs::read_to_string(&path).unwrap().contains("# my project"), "the comment stays");
        assert!(nasaq_banna::notice::valid("off") && !nasaq_banna::notice::valid("loud"));
        assert!(notify_choices().contains(&"review_day"));
    }

    #[test]
    fn sound_is_the_projects_then_yours_then_on() {
        assert!(sound_on(None, None), "on when neither sets it");
        assert!(!sound_on(None, Some("off")));
        assert!(sound_on(Some("on"), Some("off")), "the project wins");
        assert!(!sound_on(Some("OFF"), Some("on")));
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(project_toml(d.path()), "# my project\n").unwrap();
        assert!(set(d.path(), "sound", Scope::Project, Some("loud")).is_err());
        set(d.path(), "sound", Scope::Project, Some("Off")).unwrap();
        assert_eq!(read_key(&project_toml(d.path()), "sound").as_deref(), Some("off"));
        assert_eq!(sound_setting(d.path()), "off");
        let player = nasaq_platform::sound::Player::new();
        assert_eq!(play_sound(&player, d.path(), "send"), nasaq_platform::sound::Played::Off, "off: nothing plays");
        let reply = sound_cmd(&player, d.path(), "approval_needed").unwrap();
        assert_eq!((reply["type"].as_str(), reply["result"].as_str()), (Some("sound"), Some("off")));
        assert!(reply["reason"].is_string(), "{reply}");
        let err = sound_cmd(&player, d.path(), "beep").unwrap_err().to_string();
        assert!(err.contains("unknown sound `beep`") && err.contains("approval_needed"), "{err}");
        set(d.path(), "sound", Scope::Project, None).unwrap();
        assert_eq!(read_key(&project_toml(d.path()), "sound"), None, "removed: inherits yours");
    }

    #[test]
    fn scopes_parse() {
        assert_eq!(Scope::parse(Some("global")).unwrap(), Scope::Default);
        assert_eq!(Scope::parse(None).unwrap(), Scope::Project);
        assert!(Scope::parse(Some("team")).is_err());
    }
}
