//! Where one attempt's commands run (ADR 0028): the project's isolation tier from Al-Muassis, and on
//! the container tier the brick's sandbox: the project's image, the brick's worktree as the only
//! project folder, the egress the project's privacy setting allows, and the secrets of the
//! connections its MIMAR+ lists. With no container runtime the attempt falls back to the host tier
//! and says so, or is blocked (`[container] fallback = "block"`).
//!
//! ```toml
//! [container]
//! egress = "open"        # none | open | allow (default: none when local_only, else open)
//! allow = ["registry.npmjs.org"]
//! fallback = "host"      # host | block
//! ```

use std::path::Path;

use nasaq_tools::sandbox::{BoxSpec, Sandbox, SecretEnv, WORKSPACE, secret_name};
use serde::{Deserialize, Serialize};

use crate::ExecHost;
use crate::run::now;

/// The network of an attempt's commands.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Egress {
    /// What the project asks for: `none`, `open` or `allow`.
    pub wanted: String,
    /// What the attempt gets: `none` or `open`.
    pub applied: String,
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub reason: String,
}

/// Where an attempt ran (`isolation` in a brick run and its evidence; engine-protocol.md).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IsolationRun {
    /// `host` or `container`: where this attempt runs.
    pub tier: String,
    /// The tier in force for the project.
    pub wanted: String,
    pub engine: Option<String>,
    pub image: Option<String>,
    pub workspace: Option<String>,
    pub egress: Egress,
    /// The secrets passed in, by name.
    #[serde(default)]
    pub secrets: Vec<String>,
    /// Why a container attempt runs on the host.
    pub fallback: Option<String>,
    /// Why an `auto` attempt's commands ask a person: it runs on the host tier where nothing
    /// stops a script that deletes outside the worktree (A43).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands_ask: Option<String>,
    pub attempt: u32,
    pub unix: u64,
}

/// The `[container]` settings of `.nasaq/project.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerSettings {
    /// `none`, `open` or `allow`.
    pub egress: String,
    pub allow: Vec<String>,
    /// `host` or `block`.
    pub fallback: String,
    pub local_only: bool,
}

/// The settings of the project at `root`.
pub fn settings(root: &Path) -> ContainerSettings {
    let table: toml::Table = std::fs::read_to_string(root.join(".nasaq").join("project.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default();
    let local_only = table.get("local_only").and_then(|v| v.as_bool()).unwrap_or(false);
    let c = table.get("container");
    let text = |k: &str| c.and_then(|t| t.get(k)).and_then(|v| v.as_str()).map(|s| s.trim().to_ascii_lowercase());
    let egress = text("egress")
        .filter(|e| matches!(e.as_str(), "none" | "open" | "allow"))
        .unwrap_or_else(|| if local_only { "none".into() } else { "open".into() });
    let allow = c
        .and_then(|t| t.get("allow"))
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default();
    let fallback = text("fallback").filter(|f| f == "block").unwrap_or_else(|| "host".into());
    ContainerSettings { egress, allow, fallback, local_only }
}

/// The egress of a container attempt of a brick that lists `connections`.
pub fn egress(s: &ContainerSettings, engine: &str, connections: &[String]) -> Egress {
    let mut e = Egress { wanted: s.egress.clone(), allow: s.allow.clone(), ..Egress::default() };
    if s.local_only {
        e.applied = "none".into();
        e.reason = "the project is local-only".into();
    } else {
        match s.egress.as_str() {
            "open" => {
                e.applied = "open".into();
                e.reason = "[container] egress is open".into();
            }
            "allow" => {
                // Neither Docker nor Podman filters by host name: the stricter choice holds.
                e.applied = "none".into();
                e.reason = format!(
                    "{engine} can't filter by host name: the network is off; set egress = \"open\" to allow it"
                );
            }
            _ => {
                e.applied = "none".into();
                e.reason = "[container] egress is none".into();
            }
        }
    }
    if e.applied == "none" && !connections.is_empty() {
        e.reason.push_str(&format!(" (the brick's connections can't be reached: {})", connections.join(", ")));
    }
    e
}

/// Where an attempt runs.
#[derive(Debug, Clone)]
pub struct Placement {
    pub record: IsolationRun,
    /// The container tier's sandbox, with the builder's worktree mounted.
    pub sandbox: Option<Sandbox>,
    /// The brick can't run: no container runtime and `fallback = "block"`.
    pub blocked: Option<String>,
}

/// Where attempt `attempt` of brick `brick` of run `run` runs, with `worktree` as its workspace.
pub async fn place(
    root: &Path,
    host: &dyn ExecHost,
    run: &str,
    brick: &str,
    attempt: u32,
    worktree: &Path,
) -> Placement {
    let desired = nasaq_muassis::desired::Desired::read(root).ok().flatten().unwrap_or_default();
    let plus = nasaq_assign::AssignStore::new(root).current().ok().flatten();
    let required = plus.as_ref().map(|p| p.requirements.isolation);
    let wanted = nasaq_muassis::isolation::effective(root, &desired, required).tier;
    let wanted = nasaq_muassis::isolation::name(wanted).to_string();
    let s = settings(root);
    let connections: Vec<String> = plus
        .as_ref()
        .and_then(|p| p.assignments.get(brick.trim_end_matches("-int")))
        .map(|a| a.connections.clone())
        .unwrap_or_default();
    let mut record =
        IsolationRun { tier: "host".into(), wanted: wanted.clone(), attempt, unix: now(), ..Default::default() };
    let host_egress = |s: &ContainerSettings| Egress {
        wanted: s.egress.clone(),
        applied: "open".into(),
        allow: s.allow.clone(),
        reason: "the host tier doesn't limit the network".into(),
    };
    if wanted != "container" {
        record.egress = host_egress(&s);
        return Placement { record, sandbox: None, blocked: None };
    }
    let Some((engine, runtime)) = host.container_runtime().await else {
        let why = "no container runtime answers (docker, podman)".to_string();
        record.egress = host_egress(&s);
        if s.fallback == "block" {
            record.fallback = Some(why.clone());
            return Placement {
                record,
                sandbox: None,
                blocked: Some(format!(
                    "the project runs on the container tier and {why}; start Docker or Podman, or set \
                     [container] fallback = \"host\""
                )),
            };
        }
        record.fallback = Some(format!("{why}: the attempt runs on the host tier"));
        return Placement { record, sandbox: None, blocked: None };
    };
    let image = nasaq_muassis::container::image(&desired);
    let [_, cache] = nasaq_muassis::container::volumes(root);
    let egress = egress(&s, &engine, &connections);
    // Secrets only for the connections the brick's MIMAR+ lists.
    let mut secrets = Vec::new();
    for c in &connections {
        for (field, value) in host.connection(c).unwrap_or_default() {
            if !value.is_empty() {
                secrets.push(SecretEnv::new(secret_name(c, &field), value));
            }
        }
    }
    secrets.sort_by(|a, b| a.name.cmp(&b.name));
    secrets.dedup_by(|a, b| a.name == b.name);
    record.tier = "container".into();
    record.engine = Some(engine.clone());
    record.image = Some(image.clone());
    record.workspace = Some(WORKSPACE.into());
    record.secrets = secrets.iter().map(|s| s.name.clone()).collect();
    let spec = BoxSpec {
        engine,
        image,
        project: nasaq_muassis::container::slug(root),
        run: run.to_string(),
        brick: brick.to_string(),
        mount: worktree.to_path_buf(),
        cache: Some(cache),
        network: egress.applied == "open",
        user: nasaq_platform::system::container_user(),
        secrets,
    };
    record.egress = egress;
    Placement { record, sandbox: Some(Sandbox::new(runtime, spec)), blocked: None }
}

/// Why an attempt in `mode` placed as `record` must ask before commands (`auto` on the host tier
/// with no OS write guard: Windows, or Linux without Landlock); `None` when it needn't.
pub fn commands_ask(record: &IsolationRun, mode: nasaq_policy::Mode, write_guard: bool) -> Option<String> {
    if record.tier != "host" || mode != nasaq_policy::Mode::Auto || write_guard {
        return None;
    }
    let why = if record.wanted == "container" {
        "this attempt runs on the host tier without the container"
    } else {
        "this attempt runs on the host tier"
    };
    Some(format!(
        "{why}, and this computer has no write guard to stop a script that deletes outside the worktree: \
         commands no allow rule covers ask, as in ask mode"
    ))
}

/// Whether this computer's OS write guard (Landlock) stops a host command writing outside its folders.
pub fn host_write_guard() -> bool {
    matches!(nasaq_platform::process::write_guard_support(), nasaq_platform::process::WriteGuardStatus::Enforced)
}

/// The application's default container runtime: Docker, then Podman, whichever answers with Linux
/// containers.
pub async fn detect() -> Option<(String, std::sync::Arc<dyn nasaq_tools::sandbox::Runtime>)> {
    let engine = nasaq_muassis::steps::engine(&nasaq_muassis::System).await?;
    let rt: std::sync::Arc<dyn nasaq_tools::sandbox::Runtime> =
        std::sync::Arc::new(nasaq_tools::sandbox::Cli::new(&engine));
    Some((engine, rt))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(toml: &str) -> ContainerSettings {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        std::fs::write(d.path().join(".nasaq/project.toml"), toml).unwrap();
        settings(d.path())
    }

    #[test]
    fn egress_comes_from_the_privacy_setting_and_never_loosens_local_only() {
        let open = with("");
        assert_eq!((open.egress.as_str(), open.fallback.as_str()), ("open", "host"));
        assert_eq!(egress(&open, "docker", &[]).applied, "open");
        let local = with("local_only = true\n[container]\negress = \"open\"\n");
        let e = egress(&local, "docker", &["supabase".into()]);
        assert_eq!(e.applied, "none");
        assert!(e.reason.contains("local-only") && e.reason.contains("supabase"), "{}", e.reason);
        assert_eq!(with("local_only = true\n").egress, "none");
        let allow = with("[container]\negress = \"allow\"\nallow = [\"registry.npmjs.org\"]\nfallback = \"block\"\n");
        let e = egress(&allow, "podman", &[]);
        assert_eq!((e.wanted.as_str(), e.applied.as_str()), ("allow", "none"), "no host filter: the stricter choice");
        assert_eq!(e.allow, ["registry.npmjs.org"]);
        assert!(e.reason.contains("podman can't filter"), "{}", e.reason);
        assert_eq!(allow.fallback, "block");
        assert_eq!(with("[container]\negress = \"sometimes\"\n").egress, "open", "unknown values use the default");
    }

    /// A host with a fake container runtime (or none); never Docker.
    struct Boxed {
        inner: crate::builder::guard_tests::Host,
        runtime: Option<std::sync::Arc<nasaq_tools::sandbox::FakeRuntime>>,
    }

    impl ExecHost for Boxed {
        fn snapshot<'a>(
            &'a self,
            root: &'a Path,
        ) -> futures_util::future::BoxFuture<'a, Result<nasaq_intake::state::ProjectState, String>> {
            self.inner.snapshot(root)
        }
        fn connect<'a>(
            &'a self,
            b: &'a str,
        ) -> futures_util::future::BoxFuture<'a, Result<crate::BuilderModel, String>> {
            self.inner.connect(b)
        }
        fn review<'a>(
            &'a self,
            r: &'a Path,
            b: &'a str,
            i: String,
        ) -> futures_util::future::BoxFuture<'a, Result<crate::ReviewAnswer, String>> {
            self.inner.review(r, b, i)
        }
        fn models(&self, root: &Path) -> Vec<String> {
            self.inner.models(root)
        }
        fn policy(&self, root: &Path, mode: nasaq_policy::Mode) -> Result<nasaq_policy::Policy, String> {
            self.inner.policy(root, mode)
        }
        fn emit(&self, msg: serde_json::Value) {
            self.inner.emit(msg)
        }
        fn log(&self, root: &Path, ev: nasaq_domain::NewEvent) {
            self.inner.log(root, ev)
        }
        fn approve<'a>(
            &'a self,
            run: &'a str,
            brick: &'a str,
            id: &'a str,
            req: &'a crate::ApprovalRequest,
        ) -> futures_util::future::BoxFuture<'a, crate::Approval> {
            self.inner.approve(run, brick, id, req)
        }
        fn connection(&self, id: &str) -> Option<std::collections::BTreeMap<String, String>> {
            (id == "supabase").then(|| [("key".to_string(), "sk-from-the-keychain-1".to_string())].into())
        }
        fn container_runtime<'a>(
            &'a self,
        ) -> futures_util::future::BoxFuture<'a, Option<(String, std::sync::Arc<dyn nasaq_tools::sandbox::Runtime>)>>
        {
            let rt = self.runtime.clone();
            Box::pin(async move {
                rt.map(|r| ("docker".to_string(), r as std::sync::Arc<dyn nasaq_tools::sandbox::Runtime>))
            })
        }
    }

    #[test]
    fn auto_commands_ask_on_a_host_with_no_write_guard() {
        use nasaq_policy::Mode;
        let host = IsolationRun { tier: "host".into(), wanted: "container".into(), ..Default::default() };
        let why = commands_ask(&host, Mode::Auto, false).expect("asks");
        assert!(why.contains("without the container") && why.contains("ask mode"), "{why}");
        assert_eq!(commands_ask(&host, Mode::Auto, true), None, "Landlock stops it");
        assert_eq!(commands_ask(&host, Mode::Ask, false), None, "ask mode asks already");
        let boxed = IsolationRun { tier: "container".into(), ..host };
        assert_eq!(commands_ask(&boxed, Mode::Auto, false), None, "the container stops it");
    }

    #[tokio::test]
    async fn a_container_project_runs_its_attempt_in_the_brick_worktree_or_says_it_fell_back() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".nasaq")).unwrap();
        let toml = |extra: &str| {
            std::fs::write(
                d.path().join(".nasaq/project.toml"),
                format!("isolation = \"container\"\nlocal_only = true\n{extra}"),
            )
            .unwrap()
        };
        toml("");
        let wt = d.path().join("wt");
        let fake = std::sync::Arc::new(nasaq_tools::sandbox::FakeRuntime::default());
        let host = Boxed { inner: Default::default(), runtime: Some(fake.clone()) };
        let p = place(d.path(), &host, "RUN-0001", "1.1.1.1", 1, &wt).await;
        assert!(p.blocked.is_none());
        assert_eq!((p.record.tier.as_str(), p.record.engine.as_deref()), ("container", Some("docker")));
        assert_eq!(p.record.egress.applied, "none", "local-only: no network");
        assert!(p.record.secrets.is_empty(), "no MIMAR+ connection, no secret");
        let sb = p.sandbox.expect("a sandbox");
        assert_eq!(sb.spec().mount, wt, "only the brick's worktree");
        assert!(!sb.spec().network);
        sb.exec("ls", "", std::time::Duration::from_secs(5)).await;
        assert_eq!(fake.seen.lock().unwrap().len(), 1, "the command went to the container");

        // No runtime: the host tier, and the record says why; or blocked when asked.
        let none = Boxed { inner: Default::default(), runtime: None };
        let p = place(d.path(), &none, "RUN-0001", "1.1.1.1", 2, &wt).await;
        assert_eq!((p.record.tier.as_str(), p.record.wanted.as_str()), ("host", "container"));
        assert!(p.record.fallback.as_deref().is_some_and(|f| f.contains("host tier")), "{:?}", p.record.fallback);
        assert!(p.sandbox.is_none() && p.blocked.is_none());
        toml("[container]\nfallback = \"block\"\n");
        let p = place(d.path(), &none, "RUN-0001", "1.1.1.1", 3, &wt).await;
        assert!(p.blocked.as_deref().is_some_and(|b| b.contains("start Docker")), "{:?}", p.blocked);

        // A host-tier project never asks for a runtime.
        std::fs::write(d.path().join(".nasaq/project.toml"), "").unwrap();
        let p = place(d.path(), &host, "RUN-0001", "1.1.1.1", 4, &wt).await;
        assert_eq!((p.record.tier.as_str(), p.record.wanted.as_str()), ("host", "host"));
        assert_eq!(fake.seen.lock().unwrap().len(), 1);
    }
}
