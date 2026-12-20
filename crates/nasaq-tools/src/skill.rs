//! skill_read: load a skill's full instructions when a task needs them.

use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use nasaq_warsha::Catalog;
use serde_json::json;

use crate::{Tool, ToolContext, ToolOutput, arg_str};

/// `skill_read`: the instructions of one skill from Al-Warsha.
pub struct Read;

impl Tool for Read {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "skill_read".into(),
            description: "Load the full instructions of a skill listed under \"Skills\" in your \
                instructions. Do this before starting a job a skill covers, then follow it; its \
                scripts run with shell_run."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Skill name, e.g. read-pdf" }
                },
                "required": ["name"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        Capability::Read
    }
    fn subject(&self, args: &Value, _ctx: &ToolContext) -> Subject {
        match args.get("name").and_then(Value::as_str) {
            Some(n) => Subject::Path(format!("skill:{n}")),
            None => Subject::None,
        }
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let name = match arg_str(&args, "name") {
                Ok(n) => n.trim().to_string(),
                Err(o) => return o,
            };
            // Read the folders again each time, so an edited or newly installed skill is used.
            let cat = Catalog::discover(ctx.root());
            match cat.load(&name) {
                Ok(text) => ToolOutput::ok(text),
                Err(e) => {
                    let names: Vec<&str> = cat.skills.iter().map(|s| s.name.as_str()).collect();
                    ToolOutput::err(format!(
                        "{e}. Available skills: {}",
                        if names.is_empty() { "none installed".to_string() } else { names.join(", ") }
                    ))
                }
            }
        })
    }
}

/// The "Skills" section of the system prompt: one line per skill, or nothing when none are installed.
pub fn skills_prompt(root: &std::path::Path) -> String {
    let cat = Catalog::discover(root);
    if cat.skills.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n\n## Skills\nSkills hold tested instructions and scripts for specific jobs. When a request \
         involves one of these jobs, call skill_read with the skill's name first and follow it.\n",
    );
    for s in &cat.skills {
        out.push_str(&format!("- {}: {}\n", s.name, s.description));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn loads_a_project_skill_and_lists_names_when_missing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let h = dir.path().join(".nasaq").join("hiraf").join("demo");
        std::fs::create_dir_all(h.join("skills").join("say-hi")).expect("dirs");
        std::fs::write(h.join("hirfa.toml"), "[hirfa]\nid = \"demo\"\n[provides]\nskills = [\"skills/say-hi\"]\n")
            .expect("manifest");
        std::fs::write(
            h.join("skills").join("say-hi").join("SKILL.md"),
            "---\nname: say-hi\ndescription: Greets people.\n---\nSay hi from {skill_dir}.\n",
        )
        .expect("skill");
        let ctx = ToolContext::new(dir.path()).expect("ctx");

        let out = Read.execute(json!({ "name": "say-hi" }), &ctx).await;
        assert!(!out.is_error, "{}", out.content);
        assert!(out.content.contains("Say hi from ") && !out.content.contains("{skill_dir}"));

        let missing = Read.execute(json!({ "name": "nope" }), &ctx).await;
        assert!(missing.is_error && missing.content.contains("say-hi"), "{}", missing.content);
        assert!(skills_prompt(dir.path()).contains("- say-hi: Greets people."));
    }
}
