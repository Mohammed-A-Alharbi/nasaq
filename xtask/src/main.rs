//! Repository checks that keep the codebase in order as it grows.
//!
//! `cargo xtask check` runs every check and fails with a list of problems.
//! Each check enforces a rule from NASAQ.md; the rule's name is printed with
//! each problem so the fix is easy to find.

mod bench;
mod bench_assign;
mod bench_pipeline;
mod bench_plan;
mod status;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct LayerFile {
    crates: BTreeMap<String, u8>,
    rules: Rules,
    #[serde(default)]
    exception: Vec<Exception>,
}

#[derive(Deserialize)]
struct Rules {
    platform_crates: Vec<String>,
}

#[derive(Deserialize)]
struct Exception {
    #[serde(rename = "crate")]
    krate: String,
    rule: String,
    #[allow(dead_code)]
    reason: String,
}

struct Member {
    name: String,
    dir: PathBuf,
    description: Option<String>,
    deps: Vec<String>,
}

#[derive(Default)]
struct Report {
    problems: Vec<(String, String)>,
}

impl Report {
    fn add(&mut self, rule: &str, msg: impl Into<String>) {
        self.problems.push((rule.to_string(), msg.into()));
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("check") | None => run_checks(),
        Some("status") => {
            let root = workspace_root();
            let hub = match args.get(1).map(String::as_str) {
                Some("--hub-json") => match args.get(2) {
                    Some(p) => Some(std::path::PathBuf::from(p)),
                    None => {
                        eprintln!("status: --hub-json needs a path");
                        return ExitCode::FAILURE;
                    }
                },
                Some(other) => {
                    eprintln!("status: unknown argument {other} (try --hub-json <path>)");
                    return ExitCode::FAILURE;
                }
                None => None,
            };
            let done = status::sync(&root, false).and_then(|_| match &hub {
                Some(p) => status::write_hub_json(&root, p)
                    .map(|()| println!("wrote {} and {}", status::ROADMAP_MD, p.display())),
                None => {
                    println!("wrote {}", status::ROADMAP_MD);
                    Ok(())
                }
            });
            match done {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("status: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("bench") => bench::main(&workspace_root(), &args[1..]),
        Some(other) => {
            eprintln!("unknown task `{other}`. Available: check, status, bench");
            ExitCode::FAILURE
        }
    }
}

fn run_checks() -> ExitCode {
    let root = workspace_root();
    let mut report = Report::default();
    let layers: LayerFile = match std::fs::read_to_string(root.join("layers.toml"))
        .map_err(|e| e.to_string())
        .and_then(|t| toml::from_str(&t).map_err(|e| e.to_string()))
    {
        Ok(l) => l,
        Err(e) => {
            eprintln!("cannot read layers.toml: {e}");
            return ExitCode::FAILURE;
        }
    };
    let members = workspace_members(&root);

    check_layers(&layers, &members, &mut report);
    check_platform_cfg(&layers, &members, &mut report);
    check_metadata(&members, &mut report);
    check_brand_tokens(&root, &mut report);
    match status::sync(&root, true) {
        Ok(stale) => {
            for f in stale {
                report.add("status-generated", format!("{f} is out of date; run `cargo xtask status`"));
            }
        }
        Err(e) => report.add("status-generated", e),
    }

    if report.problems.is_empty() {
        println!("xtask check: all {} checks passed for {} crates", 5, members.len());
        ExitCode::SUCCESS
    } else {
        eprintln!("xtask check found {} problem(s):", report.problems.len());
        for (rule, msg) in &report.problems {
            eprintln!("  [{rule}] {msg}");
        }
        eprintln!("\nRules are described in NASAQ.md (section \"Enforced rules\").");
        ExitCode::FAILURE
    }
}

fn workspace_root() -> PathBuf {
    // xtask lives in <root>/xtask.
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask has a parent").to_path_buf()
}

fn workspace_members(root: &Path) -> Vec<Member> {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["metadata", "--format-version", "1", "--no-deps"])
        .current_dir(root)
        .output()
        .expect("run cargo metadata");
    assert!(out.status.success(), "cargo metadata failed: {}", String::from_utf8_lossy(&out.stderr));
    let meta: Value = serde_json::from_slice(&out.stdout).expect("cargo metadata JSON");
    let names: BTreeSet<String> =
        meta["packages"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"] != "xtask")
        .map(|p| Member {
            name: p["name"].as_str().unwrap().to_string(),
            dir: Path::new(p["manifest_path"].as_str().unwrap()).parent().unwrap().to_path_buf(),
            description: p["description"].as_str().map(str::to_string),
            deps: p["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|d| d["name"].as_str())
                .filter(|n| names.contains(*n))
                .map(str::to_string)
                .collect(),
        })
        .collect()
}

fn excepted(layers: &LayerFile, krate: &str, rule: &str) -> bool {
    layers.exception.iter().any(|e| e.krate == krate && e.rule == rule)
}

/// Rules 1–2: every crate has a layer; dependencies only point down.
fn check_layers(layers: &LayerFile, members: &[Member], r: &mut Report) {
    for m in members {
        let Some(&layer) = layers.crates.get(&m.name) else {
            r.add("layer-listed", format!("`{}` is not in layers.toml; add it with its layer", m.name));
            continue;
        };
        for dep in &m.deps {
            match layers.crates.get(dep) {
                Some(&dl) if dl > layer => r.add(
                    "layer-direction",
                    format!("`{}` (L{layer}) depends on `{dep}` (L{dl}); dependencies must point to the same or a lower layer", m.name),
                ),
                _ => {}
            }
        }
    }
    let names: BTreeSet<&str> = members.iter().map(|m| m.name.as_str()).collect();
    for listed in layers.crates.keys() {
        if !names.contains(listed.as_str()) {
            r.add("layer-listed", format!("layers.toml lists `{listed}`, which is not a workspace crate; remove it"));
        }
    }
}

/// Rule 3: OS-specific code lives only in the platform layer.
fn check_platform_cfg(layers: &LayerFile, members: &[Member], r: &mut Report) {
    const MARKERS: [&str; 7] =
        ["target_os", "cfg(windows", "cfg!(windows", "cfg(unix", "cfg!(unix", "cfg(not(windows", "cfg(not(unix"];
    for m in members {
        if layers.rules.platform_crates.contains(&m.name) || excepted(layers, &m.name, "platform-cfg") {
            continue;
        }
        for file in rust_files(&m.dir.join("src")) {
            let Ok(text) = std::fs::read_to_string(&file) else { continue };
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            if let Some(marker) = MARKERS.iter().find(|mk| compact.contains(*mk)) {
                r.add(
                    "platform-cfg",
                    format!("{} uses `{marker}`; OS-specific code belongs in nasaq-platform", file.display()),
                );
            }
        }
    }
}

/// Every crate describes itself and inherits workspace settings.
fn check_metadata(members: &[Member], r: &mut Report) {
    for m in members {
        if m.description.as_deref().is_none_or(str::is_empty) {
            r.add("crate-metadata", format!("`{}` has no `description` in Cargo.toml", m.name));
        }
        let manifest = std::fs::read_to_string(m.dir.join("Cargo.toml")).unwrap_or_default();
        for key in ["version.workspace = true", "edition.workspace = true"] {
            if !manifest.contains(key) {
                r.add("crate-metadata", format!("`{}` Cargo.toml should have `{key}`", m.name));
            }
        }
    }
}

/// Brand rule: tokens.json, nasaq.tokens.css and nasaq_theme.dart change together.
fn check_brand_tokens(root: &Path, r: &mut Report) {
    let brand = root.join("brand");
    let (Ok(json), Ok(css), Ok(dart)) = (
        std::fs::read_to_string(brand.join("tokens.json")),
        std::fs::read_to_string(brand.join("css/nasaq.tokens.css")),
        std::fs::read_to_string(brand.join("flutter/nasaq_theme.dart")),
    ) else {
        r.add("brand-tokens", "brand/tokens.json, css/nasaq.tokens.css or flutter/nasaq_theme.dart is missing");
        return;
    };
    let tokens: Value = match serde_json::from_str(&json) {
        Ok(v) => v,
        Err(e) => {
            r.add("brand-tokens", format!("brand/tokens.json is not valid JSON: {e}"));
            return;
        }
    };
    let css = css.to_ascii_uppercase();
    let dart = dart.to_ascii_uppercase();
    for theme in ["dark", "light"] {
        let Some(colors) = tokens["color"][theme].as_object() else {
            r.add("brand-tokens", format!("tokens.json has no color.{theme}"));
            continue;
        };
        for (role, value) in colors {
            let Some(hex) = value.as_str() else { continue };
            let hex = hex.trim_start_matches('#').to_ascii_uppercase();
            if !css.contains(&format!("#{hex}")) {
                r.add("brand-tokens", format!("color.{theme}.{role} #{hex} is missing from css/nasaq.tokens.css"));
            }
            if !dart.contains(&format!("0XFF{hex}")) {
                r.add("brand-tokens", format!("color.{theme}.{role} #{hex} is missing from flutter/nasaq_theme.dart"));
            }
        }
    }
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(rust_files(&p));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out
}
