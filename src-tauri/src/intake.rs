//! Drafting a feature session from a backlog task: a one-shot `claude -p` proposes the
//! branch name and the agent's first message, and a template stands in when it can't.
//! The user edits both before the session is created.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;

use crate::backlog::Task;
use crate::error::{AppError, AppResult};
use crate::git;
use crate::launch::Program;

/// The model that drafts: the draft is short and the user edits it anyway.
const MODEL: &str = "haiku";

/// How long the draft may take before the template is used instead.
const TIMEOUT: Duration = Duration::from_secs(60);

/// The structured output asked of the CLI.
const SCHEMA: &str = r#"{"type":"object","properties":{"branchName":{"type":"string"},"firstMessage":{"type":"string"}},"required":["branchName","firstMessage"],"additionalProperties":false}"#;

/// A proposed branch name and first message for a feature session.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub branch_name: String,
    pub first_message: String,
    /// Why Claude's draft isn't used, when this is the template.
    pub fallback_reason: Option<String>,
}

/// The task as the agent and the drafting model see it: number and title, then epic and
/// priority when set, then the description.
pub fn task_text(task: &Task, epic: Option<&str>) -> String {
    let mut text = format!("Backlog task #{}: {}", task.id, task.title.trim());
    let mut facts = Vec::new();
    if let Some(epic) = epic.map(str::trim).filter(|e| !e.is_empty()) {
        facts.push(format!("Epic: {epic}"));
    }
    if let Some(priority) = &task.priority {
        facts.push(format!("Priority: {}", priority.to_lowercase()));
    }
    if !facts.is_empty() {
        text.push_str("\n\n");
        text.push_str(&facts.join("\n"));
    }
    let description = task.description.trim();
    if !description.is_empty() {
        text.push_str("\n\n");
        text.push_str(description);
    }
    text
}

/// Lowercase words of the title joined by hyphens, cut at a word boundary.
fn slug(title: &str, max: usize) -> String {
    let mut out = String::new();
    for word in title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
    {
        let extra = if out.is_empty() { word.len() } else { word.len() + 1 };
        if out.len() + extra > max {
            break;
        }
        if !out.is_empty() {
            out.push('-');
        }
        out.push_str(&word);
    }
    out
}

/// The draft used when Claude's isn't available: `feat/<number>-<slug>` and the task text.
pub fn template(task: &Task, epic: Option<&str>, reason: Option<String>) -> Draft {
    let slug = slug(&task.title, 40);
    let branch_name = if slug.is_empty() {
        format!("feat/{}", task.id)
    } else {
        format!("feat/{}-{slug}", task.id)
    };
    Draft {
        branch_name,
        first_message: format!("{}\n\nImplement this task.", task_text(task, epic)),
        fallback_reason: reason,
    }
}

/// What the drafting model is asked.
fn prompt(task: &Task, epic: Option<&str>) -> String {
    format!(
        "You are drafting how a coding agent will start work on a backlog task. Reply only \
         through the structured output.\n\n\
         branchName: the git branch for the work, in lowercase kebab-case, prefixed feat/ for \
         new behavior or fix/ for a bug, then the task number, at most 50 characters. \
         Example: feat/12-export-reviews.\n\n\
         firstMessage: the first message the agent receives. Start with the task exactly as \
         given below, unchanged. Then add at most a few sentences: where to begin, or what is \
         ambiguous and should be settled with the user first. Don't invent requirements, and \
         don't restate the repository's conventions: the agent already has its CLAUDE.md.\n\n\
         The task:\n\n{}",
        task_text(task, epic)
    )
}

/// The CLI arguments for the draft: print mode, the small model, structured output, no
/// tools, no MCP servers and no saved session. Verified with CLI 2.1.340.
pub fn args(prompt: &str) -> Vec<String> {
    [
        "-p",
        "--model",
        MODEL,
        "--output-format",
        "json",
        "--json-schema",
        SCHEMA,
        "--no-session-persistence",
        "--tools",
        "",
        "--strict-mcp-config",
        prompt,
    ]
    .map(String::from)
    .to_vec()
}

/// Reads the branch name and first message from the CLI's JSON result: the
/// `structured_output` object, or the `result` text when it holds the same JSON.
pub fn parse(stdout: &str) -> AppResult<(String, String)> {
    let invalid = |m: &str| AppError::Invalid(m.to_string());
    let json: Value = serde_json::from_str(stdout.trim()).map_err(|_| invalid("Claude's reply wasn't JSON"))?;
    if json.get("is_error").and_then(Value::as_bool) == Some(true) {
        let detail = json.get("result").and_then(Value::as_str).unwrap_or("no details");
        return Err(AppError::Invalid(format!("Claude reported an error: {detail}")));
    }
    let output = match json.get("structured_output") {
        Some(o) if o.is_object() => o.clone(),
        _ => json
            .get("result")
            .and_then(Value::as_str)
            .and_then(|r| serde_json::from_str::<Value>(r).ok())
            .ok_or_else(|| invalid("Claude's reply had no draft"))?,
    };
    let field = |name: &str| {
        output
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    match (field("branchName"), field("firstMessage")) {
        (Some(branch), Some(message)) => Ok((branch, message)),
        _ => Err(invalid("Claude's draft was missing the branch name or the message")),
    }
}

/// Runs the draft in the repository's main checkout and waits for it, at most `timeout`.
fn run(program: &Program, repo: &Path, prompt: &str, timeout: Duration) -> AppResult<String> {
    let Program::Exe(path) = program else {
        // cmd can't carry the prompt's quotes and line breaks.
        return Err(AppError::Invalid("drafting needs the native Claude Code install".into()));
    };
    let mut cmd = Command::new(path);
    cmd.args(args(prompt))
        .current_dir(repo)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    git::hide_console_window(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::Invalid(format!("could not start Claude Code: {e}")))?;
    let mut stdout = child.stdout.take().ok_or_else(|| AppError::Invalid("no output from Claude Code".into()))?;
    let reader = std::thread::spawn(move || {
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        out
    });
    let deadline = Instant::now() + timeout;
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(AppError::Invalid("Claude took too long to draft".into()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    reader.join().map_err(|_| AppError::Invalid("reading Claude's reply failed".into()))
}

/// Claude's draft for the task, or the template with the reason Claude's isn't there.
pub fn draft(program: AppResult<Program>, repo: &Path, task: &Task, epic: Option<&str>) -> Draft {
    let result = program.and_then(|p| run(&p, repo, &prompt(task, epic), TIMEOUT)).and_then(|out| parse(&out));
    match result {
        Ok((branch_name, first_message)) => Draft { branch_name, first_message, fallback_reason: None },
        Err(e) => template(task, epic, Some(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task() -> Task {
        Task {
            id: 12,
            title: "Export reviews as markdown".into(),
            description: "Add an Export button to the review screen.\n".into(),
            status: "TODO".into(),
            created: "2026-12-01".into(),
            resolution: None,
            priority: Some("MEDIUM".into()),
            epic_id: Some(3),
        }
    }

    #[test]
    fn the_task_text_has_the_number_title_facts_and_description() {
        assert_eq!(
            task_text(&task(), Some("Review studio")),
            "Backlog task #12: Export reviews as markdown\n\nEpic: Review studio\nPriority: medium\n\n\
             Add an Export button to the review screen."
        );
        let bare = Task { description: " ".into(), priority: None, ..task() };
        assert_eq!(task_text(&bare, None), "Backlog task #12: Export reviews as markdown");
    }

    #[test]
    fn the_template_names_the_branch_after_the_task() {
        let d = template(&task(), None, Some("why".into()));
        assert_eq!(d.branch_name, "feat/12-export-reviews-as-markdown");
        assert!(d.first_message.starts_with("Backlog task #12: Export reviews as markdown"));
        assert!(d.first_message.ends_with("Implement this task."));
        assert_eq!(d.fallback_reason.as_deref(), Some("why"));

        let odd = Task { title: "Ünïcode — only?!".into(), ..task() };
        assert_eq!(template(&odd, None, None).branch_name, "feat/12-n-code-only");
        let none = Task { title: "???".into(), ..task() };
        assert_eq!(template(&none, None, None).branch_name, "feat/12");
    }

    #[test]
    fn slugs_stop_at_a_word_boundary() {
        assert_eq!(slug("Add a very long title that goes on", 20), "add-a-very-long");
        assert_eq!(slug("abcdefghijklmnopqrstuvwxyz", 10), "");
    }

    #[test]
    fn the_prompt_is_the_last_argument_after_the_flags() {
        let a = args("hello\n\"world\"");
        assert_eq!(a.last().unwrap(), "hello\n\"world\"");
        assert_eq!(a[..3], ["-p", "--model", "haiku"]);
        let tools = a.iter().position(|x| x == "--tools").unwrap();
        assert_eq!(a[tools + 1], "");
        assert!(prompt(&task(), None).contains("Backlog task #12: Export reviews as markdown"));
    }

    #[test]
    fn a_recorded_draft_parses() {
        let out = include_str!("../tests/fixtures/intake/draft.json");
        let (branch, message) = parse(out).unwrap();
        assert_eq!(branch, "feature/task-12-export-reviews-markdown");
        assert!(message.starts_with("Implement backlog task #12"));
    }

    #[test]
    fn the_result_text_is_used_without_structured_output() {
        let out = r#"{"is_error":false,"result":"{\"branchName\":\"feat/1-x\",\"firstMessage\":\"Do x\"}"}"#;
        assert_eq!(parse(out).unwrap(), ("feat/1-x".into(), "Do x".into()));
    }

    #[test]
    fn errors_and_incomplete_drafts_are_reported() {
        let err = parse(r#"{"is_error":true,"result":"Not logged in"}"#).unwrap_err().to_string();
        assert!(err.contains("Not logged in"), "{err}");
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"structured_output":{"branchName":" ","firstMessage":"x"}}"#).is_err());
        assert!(parse(r#"{"result":"plain text"}"#).is_err());
    }

    #[test]
    fn without_claude_the_template_is_used_with_the_reason() {
        let d = draft(Err(AppError::Invalid("no claude".into())), Path::new("."), &task(), None);
        assert_eq!(d.branch_name, "feat/12-export-reviews-as-markdown");
        assert_eq!(d.fallback_reason.as_deref(), Some("no claude"));
        let shim = draft(Ok(Program::CmdShim("claude.cmd".into())), Path::new("."), &task(), None);
        assert!(shim.fallback_reason.unwrap().contains("native"));
    }
}
