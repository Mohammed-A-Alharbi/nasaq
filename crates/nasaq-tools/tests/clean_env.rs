//! A builder's commands get no secrets from NASAQ's own environment (ADR 0027). Its own test
//! binary: it sets a variable for this process, which no other test here reads.

use nasaq_tools::{ToolContext, ToolRegistry};
use serde_json::json;

const NAME: &str = "NASAQ_TEST_FAKE_API_KEY";
const VALUE: &str = "fake-value-7c1d9e2b44";

#[tokio::test]
async fn secret_variables_are_left_out_of_a_builders_commands() {
    // SAFETY: the only test in this binary, set before any thread reads the environment.
    unsafe { std::env::set_var(NAME, VALUE) };
    let dir = tempfile::tempdir().unwrap();
    let show = if nasaq_tools::shell_name() == "PowerShell" {
        format!("Write-Output \"[$env:{NAME}]\"")
    } else {
        format!("echo \"[${NAME}]\"")
    };
    let reg = ToolRegistry::builtin();
    let shell = reg.get("shell_run").unwrap();

    let plain = ToolContext::new(dir.path()).unwrap();
    let out = shell.execute(json!({ "command": show }), &plain).await;
    assert!(out.content.contains(VALUE), "a chat session's commands see the environment: {}", out.content);
    assert!(!plain.redact(&out.content).0.contains(VALUE), "but the model never does");

    let builder = ToolContext::new(dir.path()).unwrap().with_clean_env();
    let out = shell.execute(json!({ "command": show }), &builder).await;
    assert!(out.content.contains("[]") && !out.content.contains(VALUE), "{}", out.content);
}
