//! The desired environment, `.nasaq/env/env.toml` (pipeline.md §8.3): written from the MIMAR+
//! `requirements` when missing; later requirements are added to it, and nothing a person wrote is
//! removed or reordered (the file is edited in place, comments kept).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use nasaq_assign::Requirements;
use serde::{Deserialize, Serialize};
use toml_edit::{Array, DocumentMut, Item, Table, value};

use crate::EnvError;
use crate::model::Isolation;

/// Schema of `env.toml`.
pub const ENV_SCHEMA: u32 = 1;

/// `[isolation]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IsolationToml {
    #[serde(default)]
    pub tier: Option<Isolation>,
    /// `user` when a person chose it with `set_isolation`; then it wins.
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub by: Option<String>,
    /// The container image (container tier); chosen from the runtimes when empty.
    #[serde(default)]
    pub image: Option<String>,
}

/// A list under `required`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Required {
    #[serde(default)]
    pub required: Vec<String>,
}

/// `[mcp]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct McpToml {
    #[serde(default)]
    pub servers: Vec<String>,
}

/// `[ports]`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PortsToml {
    #[serde(default)]
    pub required: Vec<u16>,
}

/// `[services.<name>]`: a local service in a container.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Service {
    #[serde(default)]
    pub image: String,
    /// `host:container`.
    #[serde(default)]
    pub ports: Vec<String>,
    /// A named volume for its data.
    #[serde(default)]
    pub volume: Option<String>,
    /// Where the volume is mounted inside.
    #[serde(default)]
    pub mount: Option<String>,
    /// Plain settings (never secrets).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// `env.toml`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Desired {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub isolation: IsolationToml,
    #[serde(default)]
    pub runtimes: BTreeMap<String, String>,
    #[serde(default)]
    pub tools: Required,
    #[serde(default)]
    pub hiraf: Required,
    #[serde(default)]
    pub connections: Required,
    #[serde(default)]
    pub mcp: McpToml,
    #[serde(default)]
    pub services: BTreeMap<String, Service>,
    #[serde(default)]
    pub ports: PortsToml,
}

/// A local service NASAQ knows how to run from its name alone.
pub fn known_service(name: &str) -> Option<Service> {
    let s = |image: &str, port: &str, mount: &str, env: &[(&str, &str)]| Service {
        image: image.into(),
        ports: vec![port.into()],
        volume: Some(format!("{name}-data")),
        mount: Some(mount.into()),
        env: env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
    };
    Some(match name {
        "postgres" | "postgresql" | "testdb" => s(
            "postgres:17",
            "5433:5432",
            "/var/lib/postgresql/data",
            &[("POSTGRES_PASSWORD", "postgres"), ("POSTGRES_DB", "app")],
        ),
        "redis" => s("redis:7", "6380:6379", "/data", &[]),
        "mysql" => {
            s("mysql:8", "3307:3306", "/var/lib/mysql", &[("MYSQL_ROOT_PASSWORD", "mysql"), ("MYSQL_DATABASE", "app")])
        }
        "mongo" | "mongodb" => s("mongo:8", "27018:27017", "/data/db", &[]),
        _ => return None,
    })
}

impl Desired {
    /// The desired state the requirements ask for.
    pub fn from_requirements(r: &Requirements) -> Self {
        let mut connections: BTreeSet<String> = r.connections.iter().cloned().collect();
        connections.extend(r.to_connect.iter().cloned());
        Self {
            schema: ENV_SCHEMA,
            isolation: IsolationToml { tier: Some(r.isolation), source: Some("plan".into()), ..Default::default() },
            runtimes: r.runtimes.clone(),
            tools: Required { required: r.system_tools.clone() },
            hiraf: Required { required: r.hiraf.clone() },
            connections: Required { required: connections.into_iter().collect() },
            mcp: McpToml { servers: r.mcp_servers.clone() },
            services: r.services.iter().map(|n| (n.clone(), known_service(n).unwrap_or_default())).collect(),
            ports: PortsToml { required: r.ports.clone() },
        }
    }

    /// Reads `env.toml`; `None` when it doesn't exist.
    pub fn read(root: &Path) -> Result<Option<Self>, EnvError> {
        let path = path(root);
        match std::fs::read_to_string(&path) {
            Ok(t) => {
                let d: Desired =
                    toml::from_str(&t).map_err(|e| EnvError::Parse { path: path.clone(), message: e.to_string() })?;
                if d.schema > ENV_SCHEMA {
                    return Err(EnvError::Parse {
                        path,
                        message: format!("schema {} is newer than this NASAQ", d.schema),
                    });
                }
                Ok(Some(d))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(EnvError::Io { path, source: e }),
        }
    }
}

/// `.nasaq/env/env.toml`.
pub fn path(root: &Path) -> std::path::PathBuf {
    root.join(".nasaq").join("env").join("env.toml")
}

const HEADER: &str = "# The environment this project needs (pipeline.md §8.3): the desired state, committed.\n\
# Al-Muassis writes it from MIMAR+ and adds new requirements; edit it freely. Secrets never go here.\n";

fn strings(v: &[String]) -> Array {
    v.iter().map(String::as_str).collect()
}

/// Adds the list `items` under `table.key` (`required` or `servers`): new entries appended.
fn add_list(doc: &mut DocumentMut, table: &str, key: &str, items: &[String]) -> bool {
    if items.is_empty() {
        return false;
    }
    let t = doc.entry(table).or_insert(Item::Table(Table::new()));
    let Some(t) = t.as_table_mut() else { return false };
    let arr = t.entry(key).or_insert(value(Array::new()));
    let Some(arr) = arr.as_array_mut() else { return false };
    let have: BTreeSet<String> = arr.iter().filter_map(|v| v.as_str().map(String::from)).collect();
    let mut changed = false;
    for i in items.iter().filter(|i| !have.contains(*i)) {
        arr.push(i.as_str());
        changed = true;
    }
    changed
}

/// Writes `env.toml` from `wanted` when it is missing, else adds what `wanted` has and the file
/// hasn't (with `write` false, only works it out). Returns the desired state now in force, and
/// whether the file changed (or would).
pub fn merge_with(root: &Path, wanted: &Desired, write: bool) -> Result<(Desired, bool), EnvError> {
    let path = path(root);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(EnvError::Io { path, source: e }),
    };
    let mut doc: DocumentMut = match &text {
        Some(t) => t
            .parse()
            .map_err(|e: toml_edit::TomlError| EnvError::Parse { path: path.clone(), message: e.to_string() })?,
        None => {
            let mut d = DocumentMut::new();
            d["schema"] = value(ENV_SCHEMA as i64);
            d
        }
    };
    let mut changed = text.is_none();
    if let Some(tier) = wanted.isolation.tier {
        let iso = doc.entry("isolation").or_insert(Item::Table(Table::new()));
        if let Some(t) = iso.as_table_mut() {
            let current = t.get("tier").and_then(|v| v.as_str()).and_then(Isolation::parse);
            let user = t.get("source").and_then(|v| v.as_str()) == Some("user");
            // The plan may raise the tier, never lower it; a person's choice stays.
            if current.is_none() || (!user && current < Some(tier)) {
                t["tier"] = value(if tier == Isolation::Container { "container" } else { "host" });
                t["source"] = value(wanted.isolation.source.clone().unwrap_or_else(|| "plan".into()));
                changed = true;
            }
        }
    }
    if !wanted.runtimes.is_empty() {
        let rt = doc.entry("runtimes").or_insert(Item::Table(Table::new()));
        if let Some(t) = rt.as_table_mut() {
            for (k, v) in &wanted.runtimes {
                if !t.contains_key(k) {
                    t[k] = value(v.as_str());
                    changed = true;
                }
            }
        }
    }
    changed |= add_list(&mut doc, "tools", "required", &wanted.tools.required);
    changed |= add_list(&mut doc, "hiraf", "required", &wanted.hiraf.required);
    changed |= add_list(&mut doc, "connections", "required", &wanted.connections.required);
    changed |= add_list(&mut doc, "mcp", "servers", &wanted.mcp.servers);
    if !wanted.ports.required.is_empty() {
        let ports: Vec<String> = wanted.ports.required.iter().map(|p| p.to_string()).collect();
        let t = doc.entry("ports").or_insert(Item::Table(Table::new()));
        if let Some(t) = t.as_table_mut() {
            let arr = t.entry("required").or_insert(value(Array::new()));
            if let Some(arr) = arr.as_array_mut() {
                let have: BTreeSet<i64> = arr.iter().filter_map(|v| v.as_integer()).collect();
                for p in ports.iter().filter_map(|p| p.parse::<i64>().ok()).filter(|p| !have.contains(p)) {
                    arr.push(p);
                    changed = true;
                }
            }
        }
    }
    for (name, svc) in &wanted.services {
        let services = doc.entry("services").or_insert(Item::Table(Table::new()));
        let Some(services) = services.as_table_mut() else { continue };
        services.set_implicit(true);
        if services.contains_key(name) {
            continue;
        }
        let mut t = Table::new();
        t["image"] = value(svc.image.as_str());
        t["ports"] = value(strings(&svc.ports));
        if let Some(v) = &svc.volume {
            t["volume"] = value(v.as_str());
        }
        if let Some(m) = &svc.mount {
            t["mount"] = value(m.as_str());
        }
        if !svc.env.is_empty() {
            let mut env = toml_edit::InlineTable::new();
            for (k, v) in &svc.env {
                env.insert(k, v.as_str().into());
            }
            t["env"] = value(env);
        }
        services.insert(name, Item::Table(t));
        changed = true;
    }
    let mut out = doc.to_string();
    if text.is_none() {
        out = format!("{HEADER}{out}");
    }
    if changed && write {
        nasaq_storage::write_atomic(&path, out.as_bytes())?;
    }
    let d: Desired = toml::from_str(&out).map_err(|e| EnvError::Parse { path, message: e.to_string() })?;
    Ok((d, changed))
}

/// [`merge_with`], writing the file.
pub fn merge(root: &Path, wanted: &Desired) -> Result<(Desired, bool), EnvError> {
    merge_with(root, wanted, true)
}

/// Sets `[isolation]` to a person's choice.
pub fn set_isolation(root: &Path, tier: Isolation, by: &str) -> Result<(), EnvError> {
    let path = path(root);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| format!("{HEADER}schema = {ENV_SCHEMA}\n"));
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| EnvError::Parse { path: path.clone(), message: e.to_string() })?;
    let iso = doc.entry("isolation").or_insert(Item::Table(Table::new()));
    if let Some(t) = iso.as_table_mut() {
        t["tier"] = value(if tier == Isolation::Container { "container" } else { "host" });
        t["source"] = value("user");
        t["by"] = value(by);
    }
    nasaq_storage::write_atomic(&path, doc.to_string().as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> Requirements {
        Requirements {
            isolation: Isolation::Host,
            runtimes: [("node".to_string(), "22".to_string())].into(),
            system_tools: vec!["git".into()],
            hiraf: vec!["core-tools@1.0.0".into()],
            connections: vec!["supabase".into()],
            to_connect: vec!["github".into()],
            services: vec!["postgres".into()],
            ports: vec![3000],
            ..Requirements::default()
        }
    }

    #[test]
    fn env_toml_is_written_from_the_requirements_then_only_added_to() {
        let d = tempfile::tempdir().unwrap();
        let (desired, changed) = merge(d.path(), &Desired::from_requirements(&req())).unwrap();
        assert!(changed);
        assert_eq!(desired.runtimes["node"], "22");
        assert_eq!(desired.connections.required, ["github", "supabase"]);
        assert_eq!(desired.services["postgres"].image, "postgres:17");
        assert_eq!(desired.ports.required, [3000]);
        let text = std::fs::read_to_string(path(d.path())).unwrap();
        assert!(text.starts_with("# The environment"), "{text}");

        // A person's edits stay; new requirements are added; nothing else moves.
        let edited = text.replace("node = \"22\"", "node = \"20\" # pinned by hand");
        std::fs::write(path(d.path()), &edited).unwrap();
        let mut more = req();
        more.runtimes.insert("python".into(), "3.12".into());
        more.isolation = Isolation::Container;
        let (desired, changed) = merge(d.path(), &Desired::from_requirements(&more)).unwrap();
        assert!(changed);
        assert_eq!((desired.runtimes["node"].as_str(), desired.runtimes["python"].as_str()), ("20", "3.12"));
        assert_eq!(desired.isolation.tier, Some(Isolation::Container), "the plan raised the tier");
        assert!(std::fs::read_to_string(path(d.path())).unwrap().contains("# pinned by hand"));
        let (_, again) = merge(d.path(), &Desired::from_requirements(&more)).unwrap();
        assert!(!again, "nothing new: the file isn't written");
    }

    #[test]
    fn the_plan_never_lowers_a_tier_and_a_persons_choice_stays() {
        let d = tempfile::tempdir().unwrap();
        let mut r = req();
        r.isolation = Isolation::Container;
        merge(d.path(), &Desired::from_requirements(&r)).unwrap();
        r.isolation = Isolation::Host;
        let (desired, _) = merge(d.path(), &Desired::from_requirements(&r)).unwrap();
        assert_eq!(desired.isolation.tier, Some(Isolation::Container));
        set_isolation(d.path(), Isolation::Host, "user:local").unwrap();
        r.isolation = Isolation::Container;
        let (desired, _) = merge(d.path(), &Desired::from_requirements(&r)).unwrap();
        assert_eq!(desired.isolation.tier, Some(Isolation::Host), "the person chose host");
        assert_eq!(desired.isolation.source.as_deref(), Some("user"));
    }
}
