//! `cargo xtask bench plan`: the planning benchmark (M4 exit criterion). Each task in
//! `bench/planning/tasks/` is planned in a fresh folder by the `nasaq` binary (intake, then
//! Al-Mukhattit with its questions skipped), and the result is scored by the MIMAR validator:
//! errors and warnings per task, with tokens, cost and time. Results go to
//! `bench/results/planning.jsonl` and `bench/results/PLANNING.md`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde::Deserialize;
use serde_json::{Value, json};

/// One planning task.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub mode: String,
    pub kind: String,
    /// A folder under `bench/planning/repos/`, or empty for a new product.
    #[serde(default)]
    pub repo: String,
    /// Files under `bench/planning/sources/` to attach.
    #[serde(default)]
    pub sources: Vec<String>,
    pub text: String,
}

struct Opts {
    tasks: Vec<String>,
    model: Option<String>,
    program: PathBuf,
    max_cost: f64,
    label: String,
    /// Adds to an earlier run (its stamp) instead of starting a new one.
    run: Option<String>,
}

/// Every task, in id order.
pub fn tasks(root: &Path) -> Result<Vec<Task>, String> {
    let dir = root.join("bench/planning/tasks");
    let mut out = Vec::new();
    for e in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?.filter_map(Result::ok) {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "toml") {
            let text = fs::read_to_string(&p).map_err(|e| e.to_string())?;
            let t: Task = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
            out.push(t);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

fn parse(root: &Path, args: &[String]) -> Result<Opts, String> {
    let exe = format!("nasaq{}", std::env::consts::EXE_SUFFIX);
    let mut o = Opts {
        tasks: Vec::new(),
        model: None,
        program: root.join("target/debug").join(exe),
        max_cost: 2.0,
        label: String::new(),
        run: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--tasks" => {
                o.tasks = val()?.split(',').filter(|s| !s.is_empty() && *s != "all").map(String::from).collect()
            }
            "--model" => o.model = Some(val()?),
            "--program" => o.program = PathBuf::from(val()?),
            "--max-cost" => o.max_cost = val()?.parse().map_err(|_| "--max-cost takes USD")?,
            "--label" => o.label = val()?,
            "--run" => o.run = Some(val()?),
            other => return Err(format!("unknown option {other}")),
        }
    }
    Ok(o)
}

/// Copies the folder `from` to `to`.
pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.filter_map(Result::ok) {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
    }
    Ok(())
}

/// Runs `nasaq args…` in `dir` with the scratch data folder; returns its stdout as JSON.
fn nasaq(o: &Opts, dir: &Path, data: &Path, args: &[&str]) -> Result<Value, String> {
    let out = Command::new(&o.program)
        .args(args)
        .current_dir(dir)
        .env("NASAQ_DATA", data)
        .envs(crate::bench::NASAQ_ENV)
        .output()
        .map_err(|e| format!("{}: {e}", o.program.display()))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    serde_json::from_str(&stdout).map_err(|_| {
        let err = String::from_utf8_lossy(&out.stderr);
        format!("nasaq {}: {}", args.join(" "), err.trim().lines().last().unwrap_or("no JSON"))
    })
}

/// Tokens and cost of the planner's calls, from the folder's `role.finished` events.
fn spend(o: &Opts, dir: &Path, data: &Path) -> (u64, u64, f64, u32) {
    let out = Command::new(&o.program)
        .args(["events", "-n", "2000", "--json"])
        .current_dir(dir)
        .env("NASAQ_DATA", data)
        .envs(crate::bench::NASAQ_ENV)
        .output();
    let (mut i, mut out_t, mut cost, mut calls) = (0, 0, 0.0, 0);
    if let Ok(out) = out {
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Ok(ev) = serde_json::from_str::<Value>(line) else { continue };
            if ev["kind"] == "role.finished" && ev["payload"]["role"] == "mukhattit" {
                let p = &ev["payload"];
                i += p["input_tokens"].as_u64().unwrap_or(0);
                out_t += p["output_tokens"].as_u64().unwrap_or(0);
                cost += p["cost_usd"].as_f64().unwrap_or(0.0);
                calls += 1;
            }
        }
    }
    (i, out_t, cost, calls)
}

fn count(tree: &Value, ty: &str) -> usize {
    fn go(n: &Value, ty: &str, acc: &mut usize) {
        if n["type"] == ty && n["status"] != "superseded" {
            *acc += 1;
        }
        for c in n["children"].as_array().into_iter().flatten() {
            go(c, ty, acc);
        }
    }
    let mut acc = 0;
    for n in tree.as_array().into_iter().flatten() {
        go(n, ty, &mut acc);
    }
    acc
}

fn run_task(root: &Path, o: &Opts, t: &Task, base: &Path) -> Result<Value, String> {
    let dir = base.join(&t.id);
    let (project, data) = (dir.join("project"), dir.join("data"));
    fs::create_dir_all(&project).map_err(|e| e.to_string())?;
    if !t.repo.is_empty() {
        copy_dir(&root.join("bench/planning/repos").join(&t.repo), &project)?;
    }
    if let Some(m) = &o.model {
        fs::create_dir_all(project.join(".nasaq")).map_err(|e| e.to_string())?;
        fs::write(project.join(".nasaq/project.toml"), format!("[roles]\nmukhattit = \"{m}\"\n"))
            .map_err(|e| e.to_string())?;
    }
    let started = Instant::now();
    let mut args: Vec<String> = vec!["task".into(), t.text.trim().into(), "--mode".into(), t.mode.clone()];
    for s in &t.sources {
        args.push("-a".into());
        args.push(root.join("bench/planning/sources").join(s).to_string_lossy().into_owned());
    }
    args.extend(["--cloud".into(), "never".into(), "--json".into()]);
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let task = nasaq(o, &project, &data, &argv)?;
    let req = task["task"]["id"].as_str().ok_or("intake made no request")?.to_string();
    let mut out = nasaq(o, &project, &data, &["plan", &req, "--json"]);
    let mut asked = 0;
    if let Ok(v) = &out
        && v["outcome"] == "needs_input"
    {
        asked = v["questions"]["questions"].as_array().map(Vec::len).unwrap_or(0);
        out = nasaq(o, &project, &data, &["plan", "answer", &req, "--skip-all", "--json"]);
    }
    let secs = started.elapsed().as_secs_f64();
    let (input_tokens, output_tokens, cost, calls) = spend(o, &project, &data);
    let base = json!({
        "id": t.id, "mode": t.mode, "kind": t.kind, "questions": asked, "secs": (secs * 10.0).round() / 10.0,
        "input_tokens": input_tokens, "output_tokens": output_tokens, "cost_usd": cost, "calls": calls,
    });
    let mut r = base;
    match out {
        Ok(v) if v["outcome"] == "done" => {
            let plan = &v["plan"];
            let val = &plan["validation"];
            let rules: Vec<String> = val["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f["rule"].as_str().map(String::from))
                .collect();
            r["state"] = plan["state"].clone();
            r["errors"] = val["errors"].clone();
            r["warnings"] = val["warnings"].clone();
            r["rules"] = json!(rules);
            r["pillars"] = json!(count(&plan["plan"]["tree"], "pillar"));
            r["bricks"] = json!(count(&plan["plan"]["tree"], "brick"));
            r["asas"] = json!(plan["plan"]["tree"][0]["asas"] == true);
            r["model"] = plan["plan"]["meta"]["planner"]["model"].clone();
            r["gate"] = v["gate"]["status"].clone();
        }
        Ok(v) => r["error"] = json!(format!("outcome {}", v["outcome"])),
        Err(e) => r["error"] = json!(e),
    }
    Ok(r)
}

/// `cargo xtask bench plan [--tasks p01,p02] [--model provider:model] [--max-cost USD]
/// [--program PATH] [--label TEXT] [--run STAMP]`.
pub fn main(root: &Path, args: &[String]) -> Result<(), String> {
    let o = parse(root, args)?;
    if !o.program.is_file() {
        return Err(format!(
            "{} doesn't exist: `cargo build -p nasaq-cli` first, or pass --program",
            o.program.display()
        ));
    }
    let all = tasks(root)?;
    let chosen: Vec<&Task> = all.iter().filter(|t| o.tasks.is_empty() || o.tasks.contains(&t.id)).collect();
    if chosen.is_empty() {
        return Err("no such task".into());
    }
    let stamp = o.run.clone().unwrap_or_else(super::bench::stamp);
    let base = root.join("target/bench-plan").join(stamp.replace(':', "-"));
    let history = root.join("bench/results/planning.jsonl");
    let mut total = 0.0;
    for t in chosen {
        if total >= o.max_cost {
            eprintln!("bench plan: stopping before {}: ${total:.3} spent, cap ${:.2}", t.id, o.max_cost);
            break;
        }
        eprintln!("bench plan: {} ({}, {})…", t.id, t.mode, t.kind);
        let mut r = run_task(root, &o, t, &base)?;
        total += r["cost_usd"].as_f64().unwrap_or(0.0);
        r["run"] = json!(stamp);
        r["label"] = json!(o.label);
        eprintln!(
            "  {} errors, {} warnings, {} bricks, ${:.4}, {}s{}",
            r["errors"],
            r["warnings"],
            r["bricks"],
            r["cost_usd"].as_f64().unwrap_or(0.0),
            r["secs"],
            r["error"].as_str().map(|e| format!(" — {e}")).unwrap_or_default()
        );
        // Appended task by task, so a stopped run keeps what it paid for.
        let mut text = fs::read_to_string(&history).unwrap_or_default();
        text.push_str(&r.to_string());
        text.push('\n');
        fs::write(&history, text).map_err(|e| e.to_string())?;
    }
    report(root)?;
    eprintln!("bench plan: ${total:.4} in all; folders in {}", base.display());
    Ok(())
}

/// Writes `bench/results/PLANNING.md` from the history: one table per run.
pub fn report(root: &Path) -> Result<(), String> {
    let text = fs::read_to_string(root.join("bench/results/planning.jsonl")).unwrap_or_default();
    let rows: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let mut runs: Vec<String> = Vec::new();
    for r in &rows {
        let k = r["run"].as_str().unwrap_or("").to_string();
        if !runs.contains(&k) {
            runs.push(k);
        }
    }
    let mut md = String::from(
        "# Planning benchmark results\n\nGenerated by `cargo xtask bench plan` from `planning.jsonl`; newest run first. \
         Each task is planned in a fresh folder (intake, then Al-Mukhattit with its questions skipped) and scored by \
         the MIMAR validator. Tasks: `bench/planning/tasks/`.\n",
    );
    for run in runs.iter().rev() {
        let mine: Vec<&Value> = rows.iter().filter(|r| r["run"] == run.as_str()).collect();
        let label = mine.first().and_then(|r| r["label"].as_str()).unwrap_or("");
        let model = mine.iter().find_map(|r| r["model"].as_str()).unwrap_or("?");
        let (cost, errs): (f64, u64) = (
            mine.iter().filter_map(|r| r["cost_usd"].as_f64()).sum(),
            mine.iter().filter_map(|r| r["errors"].as_u64()).sum(),
        );
        let zero = mine.iter().filter(|r| r["errors"].as_u64() == Some(0)).count();
        let failed = mine.iter().filter(|r| r["error"].is_string()).count();
        md.push_str(&format!(
            "\n## {run}{}\n\nModel `{model}` · {} tasks · {zero} with no validator errors · {failed} with no plan · {errs} validator errors in the plans made · ${cost:.4}\n\n\
             | Task | Mode | Kind | State | Errors | Warnings | Rules | Pillars | Bricks | Asas | Calls | Tokens in/out | Cost | Time |\n\
             |---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
            if label.is_empty() { String::new() } else { format!(" · {label}") },
            mine.len()
        ));
        for r in mine {
            let rules: Vec<&str> = r["rules"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect();
            let mut uniq: Vec<String> = Vec::new();
            for x in &rules {
                let n = rules.iter().filter(|y| y == &x).count();
                let s = if n > 1 { format!("{x}×{n}") } else { x.to_string() };
                if !uniq.contains(&s) {
                    uniq.push(s);
                }
            }
            let state = r["state"].as_str().map(String::from).unwrap_or_else(|| {
                let e = r["error"].as_str().unwrap_or("?").replace('|', "/");
                let e = e.split_once("error: ").map_or(e.as_str(), |(_, x)| x);
                let short: String = e.chars().take(140).collect();
                format!("no plan: {short}{}", if e.chars().count() > 140 { "…" } else { "" })
            });
            md.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{} | ${:.4} | {}s |\n",
                r["id"].as_str().unwrap_or(""),
                r["mode"].as_str().unwrap_or(""),
                r["kind"].as_str().unwrap_or(""),
                state,
                r["errors"].as_u64().map(|v| v.to_string()).unwrap_or("-".into()),
                r["warnings"].as_u64().map(|v| v.to_string()).unwrap_or("-".into()),
                if uniq.is_empty() { "-".into() } else { uniq.join(" ") },
                r["pillars"].as_u64().map(|v| v.to_string()).unwrap_or("-".into()),
                r["bricks"].as_u64().map(|v| v.to_string()).unwrap_or("-".into()),
                if r["asas"] == true { "yes" } else { "no" },
                r["calls"],
                r["input_tokens"],
                r["output_tokens"],
                r["cost_usd"].as_f64().unwrap_or(0.0),
                r["secs"]
            ));
        }
    }
    fs::write(root.join("bench/results/PLANNING.md"), md).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_twenty_tasks_load_five_per_mode_with_their_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let all = tasks(root).unwrap();
        assert_eq!(all.len(), 20);
        for mode in ["lamha", "mujaz", "mufassal", "shamil"] {
            assert_eq!(all.iter().filter(|t| t.mode == mode).count(), 5, "{mode}");
        }
        for t in &all {
            assert!(!t.text.trim().is_empty(), "{}", t.id);
            if !t.repo.is_empty() {
                assert!(root.join("bench/planning/repos").join(&t.repo).is_dir(), "{}: {}", t.id, t.repo);
            }
            for s in &t.sources {
                assert!(root.join("bench/planning/sources").join(s).is_file(), "{}: {s}", t.id);
            }
        }
        let arabic = all.iter().filter(|t| t.text.chars().any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))).count();
        assert!(arabic >= 4, "Arabic requests in every mode");
    }

    #[test]
    fn trees_are_counted_without_superseded_nodes() {
        let tree = json!([{ "type": "pillar", "children": [{ "type": "brick" }, { "type": "brick", "status": "superseded" }] }]);
        assert_eq!((count(&tree, "pillar"), count(&tree, "brick")), (1, 1));
    }
}
