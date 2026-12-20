//! The first-run checklist (`nasaq setup`, engine `setup_status`): what's ready and the one step
//! that fixes each thing that isn't. The engine works it out; the terminal and the desktop app
//! only draw it.

use std::path::Path;

use anyhow::Result;
use serde_json::{Value, json};

use crate::config::Config;

/// Whether a command runs here (`git --version` and the like).
fn runs(cmd: &str) -> bool {
    std::process::Command::new(cmd)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn item(id: &str, title: &str, ok: bool, detail: String, fix: Option<Value>, required: bool) -> Value {
    json!({ "id": id, "title": title, "ok": ok, "detail": detail, "fix": fix, "required": required })
}

/// Every check, in the order a new user should do them. Each `fix` is
/// `{label, command (terminal), action (engine command for the app), view (app screen)}`.
/// `lang` is `ar` for Arabic details, anything else for English.
pub fn status(root: &Path, lang: &str) -> Result<Value> {
    let ar = lang == "ar";
    let t = |en: String, arabic: String| if ar { arabic } else { en };
    let cfg = Config::load()?;
    let mut items = Vec::new();

    // 1. A model provider.
    let names: Vec<String> = cfg.providers.iter().map(|p| p.name.clone()).collect();
    items.push(item(
        "provider",
        "Connect a model",
        !names.is_empty(),
        if names.is_empty() {
            t(
                "No model provider yet. Paste any API key (Anthropic, OpenAI, OpenRouter, Gemini, Groq…) or use a local Ollama.".into(),
                "لا يوجد مزوّد نماذج بعد. الصق أي مفتاح API (Anthropic أو OpenAI أو OpenRouter أو Gemini أو Groq…) أو استخدم Ollama محليًا.".into(),
            )
        } else {
            t(format!("Connected: {}", names.join(", ")), format!("متصل: {}", names.join("، ")))
        },
        names.is_empty().then(|| {
            json!({ "label": "Paste an API key", "command": "nasaq provider add", "view": "settings" })
        }),
        true,
    ));

    // 2. Every role has a model it can reach.
    let roles = crate::roles::list(&cfg, root).unwrap_or_default();
    let unreachable: Vec<String> = roles
        .iter()
        .filter(|r| r["available"] == true && r["resolved"].get("error").is_some())
        .filter_map(|r| r["id"].as_str().map(str::to_string))
        .collect();
    items.push(item(
        "roles",
        "Choose a model for each role",
        !names.is_empty() && unreachable.is_empty(),
        if names.is_empty() {
            t("Needs a model provider first.".into(), "يحتاج إلى مزوّد نماذج أولًا.".into())
        } else if unreachable.is_empty() {
            t(
                "Every role has a model it can reach. Change any of them whenever you like.".into(),
                "لكل دور نموذج يصل إليه. غيّر أيًّا منها متى شئت.".into(),
            )
        } else {
            t(
                format!("No reachable model for: {}", unreachable.join(", ")),
                format!("لا نموذج متاح لهذه الأدوار: {}", unreachable.join("، ")),
            )
        },
        Some(json!({ "label": "Open roles", "command": "nasaq role list", "view": "roles" })),
        false,
    ));

    // 3. Skill packages prepared once for every project.
    let cat = nasaq_warsha::Catalog::discover(root);
    let mut missing = Vec::new();
    for h in cat.hiraf.iter().filter(|h| h.enabled) {
        let r = &h.requires;
        let py = r.python_packages.is_empty()
            || nasaq_warsha::env::find(nasaq_warsha::env::Kind::Py, &r.python_packages).is_some();
        let node = r.node_packages.is_empty()
            || nasaq_warsha::env::find(nasaq_warsha::env::Kind::Node, &r.node_packages).is_some();
        if !(py && node) {
            missing.push(h.id.clone());
        }
    }
    items.push(item(
        "skills",
        "Prepare skill packages",
        missing.is_empty(),
        if missing.is_empty() {
            t(
                format!("{} skill packages ready; their libraries are installed once for every project.", cat.hiraf.len()),
                format!("{} من حزم المهارات جاهزة؛ مكتباتها مثبّتة مرة واحدة لكل المشاريع.", cat.hiraf.len()),
            )
        } else {
            t(
                format!(
                    "Not prepared yet: {}. They get prepared the first time they're needed, or now in a minute or two.",
                    missing.join(", ")
                ),
                format!(
                    "لم تُجهَّز بعد: {}. تُجهَّز أول مرة تُحتاج فيها، أو الآن خلال دقيقة أو دقيقتين.",
                    missing.join("، ")
                ),
            )
        },
        (!missing.is_empty()).then(|| {
            json!({ "label": "Prepare now", "command": "nasaq hirfa env", "action": { "cmd": "prepare_hirfa_env" } })
        }),
        false,
    ));

    // 4. Web search.
    let search: Vec<String> = crate::capabilities::list_connections(root)
        .unwrap_or_default()
        .into_iter()
        .filter(|c| c["connected"] == true)
        .filter_map(|c| c["id"].as_str().map(str::to_string))
        .filter(|id| ["langsearch", "brave-search", "tavily", "searxng"].contains(&id.as_str()))
        .collect();
    items.push(item(
        "search",
        "Connect web search",
        !search.is_empty(),
        if search.is_empty() {
            t(
                "Agents can still read Stack Overflow and fetch pages. For general web search connect one: LangSearch (free), Brave Search, Tavily or your own SearXNG.".into(),
                "يستطيع الوكلاء قراءة Stack Overflow وجلب الصفحات. للبحث العام في الويب اربط واحدًا: LangSearch (مجاني) أو Brave Search أو Tavily أو SearXNG الخاص بك.".into(),
            )
        } else {
            t(format!("Using: {}", search.join(", ")), format!("يستخدم: {}", search.join("، ")))
        },
        search.is_empty().then(|| {
            json!({ "label": "Add a search key", "command": "nasaq connect add langsearch", "view": "capabilities" })
        }),
        false,
    ));

    // 5. Tools on this computer.
    let tools: Vec<(&str, &str, &str, bool)> = vec![
        ("git", "version control and GitHub", "إدارة الإصدارات وGitHub", runs("git")),
        ("python", "PDF, Word and image skills", "مهارات PDF وWord والصور", runs("python") || runs("python3")),
        ("node", "web apps, Cloudflare and Supabase", "تطبيقات الويب وCloudflare وSupabase", runs("node")),
    ];
    let absent: Vec<String> =
        tools.iter().filter(|x| !x.3).map(|x| format!("{} ({})", x.0, if ar { x.2 } else { x.1 })).collect();
    items.push(item(
        "tools",
        "Tools on this computer",
        absent.is_empty(),
        if absent.is_empty() {
            t("git, Python and Node are installed.".into(), "git وPython وNode مثبّتة.".into())
        } else {
            t(
                format!(
                    "Missing: {}. NASAQ can install them for you (per user) when a task needs them.",
                    absent.join("; ")
                ),
                format!("ينقص: {}. يستطيع نسق تثبيتها لك (للمستخدم فقط) حين تحتاجها مهمة.", absent.join("؛ ")),
            )
        },
        None,
        false,
    ));

    // 6. A first project.
    let projects = crate::store::registry().ok().and_then(|r| r.list().ok()).map_or(0, |l| l.len());
    items.push(item(
        "project",
        "Open or create a project",
        projects > 0,
        if projects > 0 {
            t(format!("{projects} project(s) registered."), format!("عدد المشاريع المسجّلة: {projects}."))
        } else {
            t("No projects yet.".into(), "لا مشاريع بعد.".into())
        },
        (projects == 0).then(
            || json!({ "label": "Create a project", "command": "nasaq project new \"My app\"", "view": "projects" }),
        ),
        false,
    ));

    let done = items.iter().filter(|i| i["ok"] == true).count();
    let ready = items.iter().all(|i| i["ok"] == true || i["required"] != true);
    Ok(json!({ "items": items, "done": done, "total": items.len(), "ready": ready }))
}

/// `nasaq setup`: the checklist in the terminal.
pub fn print(root: &Path, lang: &str) -> Result<()> {
    use crate::style::{p, paint};
    use anstream::println;
    let s = status(root, lang)?;
    println!("{}  {}/{} done\n", paint(p().bold, "Getting started"), s["done"], s["total"]);
    for (n, i) in s["items"].as_array().into_iter().flatten().enumerate() {
        let mark = if i["ok"] == true { paint(p().success, "✓") } else { paint(p().warning, "○") };
        println!("{mark} {}. {}", n + 1, paint(p().bold, i["title"].as_str().unwrap_or("")));
        println!("     {}", paint(p().muted, i["detail"].as_str().unwrap_or("")));
        if i["ok"] != true
            && let Some(cmd) = i["fix"]["command"].as_str()
        {
            println!("     {} {}", paint(p().subtle, "→"), paint(p().info, cmd));
        }
    }
    if s["ready"] == true {
        println!("\n{}", paint(p().success, "Ready. Run `nasaq` in any folder, or open the NASAQ app."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_command_that_isnt_there_doesnt_run() {
        assert!(!super::runs("nasaq-no-such-command-x"));
    }
}
