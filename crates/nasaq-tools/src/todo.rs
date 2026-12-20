//! todo_write: the agent's visible plan for the current task.

use futures_util::future::BoxFuture;
use nasaq_domain::{Capability, Subject, ToolSpec, Value};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Tool, ToolContext, ToolOutput};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
    Pending,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub content: String,
    pub status: TodoStatus,
}

pub fn render(todos: &[Todo]) -> String {
    todos
        .iter()
        .map(|t| {
            let mark = match t.status {
                TodoStatus::Pending => "[ ]",
                TodoStatus::InProgress => "[~]",
                TodoStatus::Completed => "[x]",
            };
            format!("{mark} {}", t.content)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub struct TodoWrite;

impl Tool for TodoWrite {
    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: "todo_write".into(),
            description: "Replace your task checklist. Use it for work with 3+ steps: list the \
                steps, keep exactly one `in_progress`, and mark steps `completed` as soon as they \
                are done. The user sees this list."
                .into(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "todos": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "content": { "type": "string" },
                                "status": { "type": "string", "enum": ["pending", "in_progress", "completed"] }
                            },
                            "required": ["content", "status"]
                        }
                    }
                },
                "required": ["todos"]
            }),
        }
    }
    fn capability(&self) -> Capability {
        // Changes only the agent's own plan state.
        Capability::Read
    }
    fn subject(&self, _args: &Value, _ctx: &ToolContext) -> Subject {
        Subject::None
    }
    fn execute<'a>(&'a self, args: Value, ctx: &'a ToolContext) -> BoxFuture<'a, ToolOutput> {
        Box::pin(async move {
            let todos: Vec<Todo> = match serde_json::from_value(args["todos"].clone()) {
                Ok(t) => t,
                Err(e) => return ToolOutput::err(format!("invalid todos: {e}")),
            };
            let text = render(&todos);
            *ctx.todos.lock().unwrap() = todos;
            ToolOutput::ok(if text.is_empty() { "(checklist cleared)".into() } else { text })
        })
    }
}
