//! Feature sessions the project manager proposes with the `stage_session` tool: no
//! worktree or agent until the user creates the session from it.

use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::mcp::Tool;

/// The tool's name in the CLI's hook inputs: `mcp__<server>__<tool>`.
pub const PERMISSION_NAME: &str = "mcp__agent-studio__stage_session";

/// What the project manager asks for, trimmed.
#[derive(Debug, PartialEq)]
struct Request {
    title: String,
    branch_name: String,
    task_id: Option<i64>,
    notes: Option<String>,
}

/// Reads the tool's arguments. The errors are for the agent.
fn parse(args: &Value) -> AppResult<Request> {
    let invalid = |m: String| AppError::Invalid(m);
    let text = |name: &str| match args.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim().to_string()).filter(|s| !s.is_empty())),
        Some(_) => Err(invalid(format!("{name} must be a string"))),
    };
    let required = |name: &str| text(name)?.ok_or_else(|| invalid(format!("{name} is required")));
    let task_id = match args.get("taskId") {
        None | Some(Value::Null) => None,
        Some(id) => Some(
            id.as_i64()
                .filter(|id| *id > 0)
                .ok_or_else(|| invalid("taskId must be the backlog task's number".into()))?,
        ),
    };
    Ok(Request { title: required("title")?, branch_name: required("branchName")?, task_id, notes: text("notes")? })
}

/// The tool, for the project manager. Its description has to be enough to use it well: a
/// resumed conversation keeps the system prompt it started with.
pub fn tool() -> Tool {
    Tool {
        name: "stage_session",
        description: "Stage a feature session in Agent Studio for the user to review. This does not \
            start anything: it adds a card to the repository's dashboard, and the user edits it and \
            creates the session, or dismisses it, when they choose. Use it when the user asks you to \
            start, stage or set up work on a feature or backlog task. Call it once per session. You \
            won't be told what the user does with it.",
        input_schema: json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "What the session is for, in a few words. For a backlog task, the task's title."
                },
                "branchName": {
                    "type": "string",
                    "description": "The new git branch: lowercase kebab-case, prefixed feat/ for new behavior or \
                        fix/ for a bug, then the task number if there is one. Example: feat/12-export-reviews."
                },
                "taskId": {
                    "type": "integer",
                    "description": "The backlog task's number, when the session is for one."
                },
                "notes": {
                    "type": "string",
                    "description": "What the session's agent should know before it plans the work: where to begin, \
                        what was decided, what to settle with the user first. It reads the backlog task itself, so \
                        don't repeat it. Without a task, describe the work here."
                }
            },
            "required": ["title", "branchName"],
            "additionalProperties": false
        }),
        call: Box::new(|args| {
            let request = parse(args).map_err(|e| e.to_string())?;
            Ok(format!(
                "Received \"{}\" on {}, but nothing was staged: this build of Agent Studio doesn't store staged \
                 sessions yet. Tell the user.",
                request.title, request.branch_name
            ))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_permission_name_matches_the_served_tool() {
        assert_eq!(PERMISSION_NAME, format!("mcp__{}__{}", crate::mcp::SERVER_NAME, tool().name));
    }

    #[test]
    fn arguments_are_trimmed_and_the_optional_ones_may_be_missing() {
        let full = json!({ "title": " Dark mode ", "branchName": "feat/7-dark-mode", "taskId": 7, "notes": "a\nb\n" });
        assert_eq!(
            parse(&full).unwrap(),
            Request {
                title: "Dark mode".into(),
                branch_name: "feat/7-dark-mode".into(),
                task_id: Some(7),
                notes: Some("a\nb".into()),
            }
        );
        let least = parse(&json!({ "title": "t", "branchName": "b", "taskId": null, "notes": " " })).unwrap();
        assert_eq!((least.task_id, least.notes), (None, None));
    }

    #[test]
    fn a_bad_argument_is_named() {
        let problem = |args: Value| parse(&args).unwrap_err().to_string();
        assert!(problem(Value::Null).contains("title is required"));
        assert!(problem(json!({ "title": "t", "branchName": " " })).contains("branchName is required"));
        assert!(problem(json!({ "title": 3, "branchName": "b" })).contains("title must be a string"));
        for id in [json!("7"), json!(0), json!(1.5)] {
            let args = json!({ "title": "t", "branchName": "b", "taskId": id });
            assert!(problem(args).contains("taskId must be"));
        }
    }

    #[test]
    fn the_reply_says_nothing_is_stored_yet() {
        let reply = (tool().call)(&json!({ "title": "t", "branchName": "feat/x" })).unwrap();
        assert!(reply.contains("feat/x") && reply.contains("nothing was staged"), "{reply}");
        assert!((tool().call)(&json!({})).unwrap_err().contains("title is required"));
    }
}
