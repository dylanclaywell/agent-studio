//! Drafting a feature session from a backlog task: a one-shot `claude -p` proposes the
//! branch name and a few notes for the agent, and a template stands in when it can't.
//! The first message is "/agent-studio:plan #N" and the notes, so the session starts by
//! planning with the app's skill (which defers to a repository's own planning flow); the
//! agent reads the task from the backlog itself. The user edits both before the session is created.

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
const SCHEMA: &str = r#"{"type":"object","properties":{"branchName":{"type":"string"},"notes":{"type":"string"}},"required":["branchName","notes"],"additionalProperties":false}"#;

/// A proposed branch name and first message for a feature session.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub branch_name: String,
    pub first_message: String,
    /// Why Claude's draft isn't used, when this is the template.
    pub fallback_reason: Option<String>,
}

/// The task as the drafting model sees it: number and title, then epic and priority when
/// set, then the description.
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

/// The first message's opening line: the planning skill, given the work's subject. The
/// notes after it reach the skill too, as the rest of its request.
fn start_line(subject: &str) -> String {
    format!("/{}:plan {subject}", crate::plugin::NAME)
}

/// How the opening line names a backlog task.
pub fn task_subject(id: impl std::fmt::Display) -> String {
    format!("#{id}")
}

/// The first message: the opening line, then the notes when there are any.
pub fn first_message(subject: &str, notes: &str) -> String {
    match notes.trim() {
        "" => start_line(subject),
        notes => format!("{}\n\n{notes}", start_line(subject)),
    }
}

/// The longest first message: it goes on the CLI's command line, which Windows caps at
/// 32,767 characters in all.
pub const MAX_FIRST_MESSAGE: usize = 16_000;

pub fn check_first_message(message: &str) -> AppResult<()> {
    if message.chars().count() > MAX_FIRST_MESSAGE {
        return Err(AppError::Invalid(format!(
            "the first message is too long: at most {MAX_FIRST_MESSAGE} characters"
        )));
    }
    Ok(())
}

/// The draft used when Claude's isn't available: `feat/<number>-<slug>` and the opening
/// line alone.
pub fn template(task: &Task, reason: Option<String>) -> Draft {
    let slug = slug(&task.title, 40);
    let branch_name = if slug.is_empty() {
        format!("feat/{}", task.id)
    } else {
        format!("feat/{}-{slug}", task.id)
    };
    Draft {
        branch_name,
        first_message: start_line(&task_subject(task.id)),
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
         notes: the agent's first message will be \"{}\", which starts it planning the work, \
         and it reads the task from the backlog itself. Add at most a few sentences after that \
         line for the plan to take into account: where to begin, or what \
         is ambiguous and should be settled with the user first. Don't restate the task, \
         don't invent requirements, and don't restate the repository's conventions: the agent \
         already has its CLAUDE.md. Leave it empty when there's nothing useful to add.\n\n\
         The task:\n\n{}",
        start_line(&task_subject(task.id)),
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

/// Reads the branch name and notes from the CLI's JSON result: the `structured_output`
/// object, or the `result` text when it holds the same JSON. The notes may be empty.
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
    let field = |name: &str| output.get(name).and_then(Value::as_str).map(str::trim).map(String::from);
    match (field("branchName").filter(|b| !b.is_empty()), field("notes")) {
        (Some(branch), Some(notes)) => Ok((branch, notes)),
        _ => Err(invalid("Claude's draft was missing the branch name or the notes")),
    }
}

/// The draft's command, in the repository's main checkout and with the Claude config
/// folder chosen for it (`CLAUDE_CONFIG_DIR`), if any.
fn command(program: &Program, config_dir: Option<&Path>, repo: &Path, prompt: &str) -> AppResult<Command> {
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
    if let Some(dir) = config_dir {
        cmd.env(crate::launch::CONFIG_DIR_VAR, dir);
    }
    Ok(cmd)
}

/// Runs the draft and waits for it, at most `timeout`.
fn run(
    program: &Program,
    config_dir: Option<&Path>,
    repo: &Path,
    prompt: &str,
    timeout: Duration,
) -> AppResult<String> {
    let mut cmd = command(program, config_dir, repo, prompt)?;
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
pub fn draft(
    program: AppResult<Program>,
    config_dir: Option<&Path>,
    repo: &Path,
    task: &Task,
    epic: Option<&str>,
) -> Draft {
    let result = program
        .and_then(|p| run(&p, config_dir, repo, &prompt(task, epic), TIMEOUT))
        .and_then(|out| parse(&out));
    match result {
        Ok((branch_name, notes)) => Draft {
            branch_name,
            first_message: first_message(&task_subject(task.id), &notes),
            fallback_reason: None,
        },
        Err(e) => template(task, Some(e.to_string())),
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
        let d = template(&task(), Some("why".into()));
        assert_eq!(d.branch_name, "feat/12-export-reviews-as-markdown");
        assert_eq!(d.first_message, "/agent-studio:plan #12");
        assert_eq!(d.fallback_reason.as_deref(), Some("why"));

        let odd = Task { title: "Ünïcode — only?!".into(), ..task() };
        assert_eq!(template(&odd, None).branch_name, "feat/12-n-code-only");
        let none = Task { title: "???".into(), ..task() };
        assert_eq!(template(&none, None).branch_name, "feat/12");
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
        let p = prompt(&task(), Some("Review studio"));
        assert!(p.contains("\"/agent-studio:plan #12\""), "{p}");
        assert!(p.contains("Backlog task #12: Export reviews as markdown\n\nEpic: Review studio"), "{p}");
    }

    #[test]
    fn a_recorded_draft_parses() {
        let out = include_str!("../tests/fixtures/intake/draft.json");
        let (branch, notes) = parse(out).unwrap();
        assert!(branch.starts_with("feat/12-"), "{branch}");
        assert!(!notes.contains("Start backlog task"), "{notes}");
    }

    #[test]
    fn the_first_message_is_the_opening_line_and_the_notes() {
        assert_eq!(first_message("#12", " Check the review screen first.\n"), "/agent-studio:plan #12\n\nCheck the review screen first.");
        assert_eq!(first_message("#12", "  "), "/agent-studio:plan #12");
    }

    /// Records the fixture: runs the real CLI (it costs a little), so it's ignored.
    /// `cargo test live_draft -- --ignored --nocapture` prints the CLI's reply.
    #[test]
    #[ignore]
    fn live_draft() {
        let program = crate::launch::find_claude_from_env().unwrap();
        let dir = crate::git::test_support::temp_repo("main");
        let out = run(&program, None, dir.path(), &prompt(&task(), Some("Review studio")), TIMEOUT).unwrap();
        println!("{out}");
        parse(&out).unwrap();
    }

    #[test]
    fn the_result_text_is_used_without_structured_output() {
        let out = r#"{"is_error":false,"result":"{\"branchName\":\"feat/1-x\",\"notes\":\"Do x\"}"}"#;
        assert_eq!(parse(out).unwrap(), ("feat/1-x".into(), "Do x".into()));
    }

    #[test]
    fn errors_and_incomplete_drafts_are_reported() {
        let err = parse(r#"{"is_error":true,"result":"Not logged in"}"#).unwrap_err().to_string();
        assert!(err.contains("Not logged in"), "{err}");
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"structured_output":{"branchName":" ","notes":"x"}}"#).is_err());
        assert!(parse(r#"{"structured_output":{"branchName":"feat/1"}}"#).is_err());
        assert_eq!(parse(r#"{"structured_output":{"branchName":"feat/1","notes":""}}"#).unwrap().1, "");
        assert!(parse(r#"{"result":"plain text"}"#).is_err());
    }

    #[test]
    fn without_claude_the_template_is_used_with_the_reason() {
        let d = draft(Err(AppError::Invalid("no claude".into())), None, Path::new("."), &task(), None);
        assert_eq!(d.branch_name, "feat/12-export-reviews-as-markdown");
        assert_eq!(d.fallback_reason.as_deref(), Some("no claude"));
        let shim = draft(Ok(Program::CmdShim("claude.cmd".into())), None, Path::new("."), &task(), None);
        assert!(shim.fallback_reason.unwrap().contains("native"));
    }

    #[test]
    fn the_draft_runs_with_the_chosen_config_folder() {
        let exe = Program::Exe("claude.exe".into());
        let var = std::ffi::OsStr::new(crate::launch::CONFIG_DIR_VAR);
        let dir = Path::new(r"C:\Users\me\.claude-personal");
        let cmd = command(&exe, Some(dir), Path::new("."), "p").unwrap();
        assert!(cmd.get_envs().any(|(k, v)| k == var && v == Some(dir.as_os_str())));
        let cmd = command(&exe, None, Path::new("."), "p").unwrap();
        assert!(cmd.get_envs().all(|(k, _)| k != var), "unchosen: the app's environment stands");
    }
}
