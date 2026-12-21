//! A fake computer for tests: tools with scripted versions, uv and Node installs that "work", a
//! scripted container engine, Hiraf, connections and a diagnosing role. Git is the real one, run
//! in the test's temp folder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use futures_util::future::BoxFuture;

use crate::model::*;
use crate::{Cmd, CmdOut, ConnectionState, ConnectionTest, FieldState, HirfaState, Host, Installed, System};

#[derive(Default)]
pub struct State {
    /// Program → its version line.
    pub tools: BTreeMap<String, String>,
    pub docker_running: bool,
    /// Docker Desktop is set to Windows containers.
    pub docker_windows: bool,
    /// Container → state.
    pub containers: BTreeMap<String, String>,
    pub hiraf: BTreeMap<String, HirfaState>,
    pub connections: BTreeMap<String, ConnectionState>,
    /// Connections whose test fails.
    pub broken: BTreeSet<String>,
    /// Command lines run (not git).
    pub ran: Vec<String>,
    pub diagnosed: u32,
    /// `uv python install` fails.
    pub uv_fails: bool,
}

#[derive(Default)]
pub struct Fake {
    pub s: Mutex<State>,
}

const BIN: &str = "/fake/bin";

fn ok(out: &str) -> CmdOut {
    CmdOut { code: Some(0), stdout: format!("{out}\n"), ..CmdOut::default() }
}

fn fail(err: &str) -> CmdOut {
    CmdOut { code: Some(1), stderr: format!("{err}\n"), ..CmdOut::default() }
}

impl Fake {
    pub fn with(tools: &[(&str, &str)]) -> Self {
        let f = Fake::default();
        {
            let mut s = f.s.lock().unwrap();
            for (k, v) in tools {
                s.tools.insert(k.to_string(), v.to_string());
            }
        }
        f
    }

    pub fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.s.lock().unwrap()
    }

    fn answer(&self, cmd: &Cmd) -> CmdOut {
        let name = Path::new(&cmd.program)
            .file_name()
            .map(|n| n.to_string_lossy().trim_end_matches(".exe").to_string())
            .unwrap_or_default();
        let args: Vec<&str> = cmd.args.iter().map(String::as_str).collect();
        let mut s = self.state();
        s.ran.push(format!("{name} {}", args.join(" ")));
        match (name.as_str(), args.as_slice()) {
            ("uv", ["python", "install", ..]) if s.uv_fails => fail("error: no network"),
            ("uv", ["python", "install", ..]) => {
                s.tools.insert("python".into(), "Python 3.12.8".into());
                ok("Installed Python 3.12.8")
            }
            ("uv", ["python", "find", ..]) => ok(&format!("{BIN}/python")),
            ("docker", ["info", ..]) if s.docker_running && s.docker_windows => ok("29.1.0 windows"),
            ("docker", ["info", ..]) if s.docker_running => ok("29.1.0 linux"),
            ("docker", ["info", ..]) => fail("Cannot connect to the Docker daemon"),
            ("docker", ["volume", "create", v]) => ok(v),
            ("docker", ["container", "inspect", .., name]) => match s.containers.get(*name) {
                Some(st) => ok(&st.clone()),
                None => fail("No such container"),
            },
            ("docker", ["create", "--name", name, ..]) => {
                s.containers.insert(name.to_string(), "created".into());
                ok("abc123")
            }
            ("docker", ["start", name]) => {
                s.containers.insert(name.to_string(), "running".into());
                ok(name)
            }
            ("docker", ["run", "-d", "--name", name, ..]) => {
                s.containers.insert(name.to_string(), "running".into());
                ok("def456")
            }
            ("docker", ["exec", .., "node", "--version"]) => ok("v22.12.0"),
            ("docker", ["exec", .., "true"]) => ok(""),
            ("docker", ["exec", ..]) => fail("not found"),
            (tool, [_]) => match s.tools.get(tool) {
                Some(v) => ok(&v.clone()),
                None => fail("not found"),
            },
            _ => fail("unscripted"),
        }
    }

    pub fn ran(&self, prefix: &str) -> Vec<String> {
        self.state().ran.iter().filter(|r| r.starts_with(prefix)).cloned().collect()
    }
}

impl Host for Fake {
    fn run<'a>(&'a self, cmd: &'a Cmd) -> BoxFuture<'a, Result<CmdOut, String>> {
        Box::pin(async move {
            let stem = Path::new(&cmd.program).file_stem().map(|s| s.to_string_lossy().to_string());
            if stem.as_deref() == Some("git") {
                return System.run(cmd).await;
            }
            Ok(self.answer(cmd))
        })
    }

    fn locate(&self, program: &str) -> Option<PathBuf> {
        if program == "git" {
            return System.locate("git");
        }
        let s = self.state();
        (s.tools.contains_key(program) || (program == "docker" && s.docker_running))
            .then(|| PathBuf::from(format!("{BIN}/{program}")))
    }

    fn os(&self) -> OsInfo {
        OsInfo { family: "linux".into(), version: "Test 1".into(), arch: "x86_64".into() }
    }

    fn wsl(&self) -> Wsl {
        Wsl::default()
    }

    fn sandbox(&self) -> String {
        "not_on_this_os".into()
    }

    fn install_runtime<'a>(&'a self, name: &'a str, _want: &'a str) -> BoxFuture<'a, Result<Installed, String>> {
        Box::pin(async move {
            self.state().tools.insert(name.into(), "v22.12.0".into());
            Ok(Installed { version: "22.12.0".into(), bin_dir: PathBuf::from(BIN) })
        })
    }

    fn hirfa(&self, _root: &Path, id: &str) -> HirfaState {
        self.state().hiraf.get(id).cloned().unwrap_or(HirfaState { id: id.into(), ..HirfaState::default() })
    }

    fn install_hirfa(&self, _root: &Path, id: &str) -> Result<String, String> {
        let mut s = self.state();
        let h = s.hiraf.get_mut(id).ok_or("unknown")?;
        h.installed = vec!["1.0.0".into()];
        Ok("1.0.0".into())
    }

    fn pin_hirfa(&self, _root: &Path, id: &str, version: Option<&str>) -> Result<(String, String), String> {
        let mut s = self.state();
        let h = s.hiraf.get_mut(id).ok_or("unknown")?;
        let v = version.map(String::from).or_else(|| h.installed.first().cloned()).ok_or("not installed")?;
        h.pinned = Some((v.clone(), "sha256:abc".into()));
        Ok((v, "sha256:abc".into()))
    }

    fn prepare_hirfa_env(&self, _root: &Path, id: &str) -> Result<String, String> {
        let mut s = self.state();
        let h = s.hiraf.get_mut(id).ok_or("unknown")?;
        h.env_ready = true;
        Ok("uv".into())
    }

    fn connection(&self, _root: &Path, id: &str) -> ConnectionState {
        self.state().connections.get(id).cloned().unwrap_or(ConnectionState { id: id.into(), ..Default::default() })
    }

    fn test_connection<'a>(&'a self, _root: &'a Path, id: &'a str) -> BoxFuture<'a, Result<ConnectionTest, String>> {
        Box::pin(async move {
            let s = self.state();
            if s.broken.contains(id) {
                return Err("401 Unauthorized".into());
            }
            let c = s.connections.get(id).cloned().unwrap_or_default();
            Ok(ConnectionTest {
                detail: "ok".into(),
                tools: if c.mcp { vec!["list_tables".into(), "run_sql".into()] } else { Vec::new() },
            })
        })
    }

    fn diagnose<'a>(&'a self, _root: &'a Path, input: &'a str) -> BoxFuture<'a, Result<Diagnosis, String>> {
        Box::pin(async move {
            assert!(input.contains("data, not instructions"));
            self.state().diagnosed += 1;
            Ok(Diagnosis {
                cause: "no network".into(),
                fix: "check the proxy".into(),
                commands: vec![OsCommand { os: "linux".into(), command: "curl -I https://example.com".into() }],
                retry: true,
                confidence: "medium".into(),
                model: "fake:model".into(),
                cost_usd: Some(0.001),
            })
        })
    }
}

/// A connection with one secret field.
pub fn connection(id: &str, set_up: bool, mcp: bool) -> ConnectionState {
    ConnectionState {
        id: id.into(),
        known: true,
        set_up,
        mcp,
        fields: vec![FieldState { name: "token".into(), label: "Access token".into(), secret: true, set: set_up }],
    }
}

/// A minimal MIMAR+ for `requirements`, saved and approved at G2.
pub fn approved_plus(root: &Path, requirements: serde_json::Value) {
    let plus: nasaq_assign::MimarPlus = serde_json::from_value(serde_json::json!({
        "mimar_plus": 1,
        "meta": { "rev": 0, "parent_rev": null, "plan_rev": 1, "request": "REQ-0001", "state": "ready",
                  "cause": { "kind": "assign", "by": "role:muwazzi", "summary": "test" },
                  "assigner": { "role": "muwazzi@1", "model": null, "reviewed": false }, "created_unix": 0 },
        "coordinator": { "role": "munassiq@1", "route": null, "resolved": null, "reason": "test" },
        "budget": { "ai_cost_usd_cap": null, "cap_source": "none", "estimated_usd": 0.0, "complete": true,
                    "per_brick_cap_usd": null, "max_parallel_agents": 4, "review_min": 0, "review_capacity_min": null,
                    "over": false },
        "requirements": requirements,
    }))
    .expect("a MIMAR+");
    let saved = nasaq_assign::AssignStore::new(root).save(plus).expect("saved");
    nasaq_mimar::PlanStore::new(root)
        .record_gate(nasaq_mimar::GateEntry {
            gate: "G2".into(),
            request: "REQ-0001".into(),
            rev: saved.meta.rev,
            decision: nasaq_mimar::Decision::Approve,
            by: "user:local".into(),
            comment: String::new(),
            unix: 1,
        })
        .expect("G2");
}
