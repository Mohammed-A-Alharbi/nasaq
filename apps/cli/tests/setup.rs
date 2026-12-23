//! `nasaq setup`: the getting-started checklist on a fresh install and after the first steps.

use std::process::{Command, Stdio};

use serde_json::Value;

fn nasaq(home: &std::path::Path, cwd: &std::path::Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nasaq"))
        .args(args)
        .current_dir(cwd)
        .env("NASAQ_DATA", home.join("data"))
        .env("NASAQ_NOTIFY", "off")
        .env("NASAQ_SOUND", "off")
        .env("NASAQ_CONFIG", home.join("config.json"))
        .env_remove("NASAQ_HIRAF")
        .stdin(Stdio::null())
        .output()
        .expect("run nasaq");
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

fn item<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["items"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap_or_else(|| panic!("no {id}"))
}

#[test]
fn a_fresh_install_says_what_to_do_first() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("config.json"), r#"{"schema_version":1}"#).unwrap();
    let work = tempfile::tempdir().unwrap();

    let (ok, out) = nasaq(home.path(), work.path(), &["setup", "--json"]);
    assert!(ok, "{out}");
    let s: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(s["ready"], false, "no provider means not ready");
    let provider = item(&s, "provider");
    assert_eq!((provider["ok"].clone(), provider["required"].clone()), (Value::Bool(false), Value::Bool(true)));
    assert_eq!(provider["fix"]["command"], "nasaq provider add");
    assert_eq!(item(&s, "project")["ok"], false);
    assert_eq!(item(&s, "search")["fix"]["command"], "nasaq connect add langsearch");
    assert_eq!(s["total"], 6);

    // A first project ticks its box.
    let (ok, out) = nasaq(
        home.path(),
        work.path(),
        &["project", "new", "Shop", "--path", work.path().join("shop").to_str().unwrap()],
    );
    assert!(ok, "{out}");
    let (_, out) = nasaq(home.path(), work.path(), &["setup", "--json"]);
    let s: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(item(&s, "project")["ok"], true);

    // Arabic details on request.
    let (_, out) = nasaq(home.path(), work.path(), &["setup", "--json", "--lang", "ar"]);
    let s: Value = serde_json::from_str(&out).unwrap();
    assert!(item(&s, "provider")["detail"].as_str().unwrap().contains("مزوّد"), "{out}");

    // The terminal form names the next step.
    let (ok, out) = nasaq(home.path(), work.path(), &["setup"]);
    assert!(ok && out.contains("nasaq provider add"), "{out}");
}
