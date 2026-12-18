//! Hooks from sessions running in a terminal. Each launch gets a `--settings` file whose
//! `http` hooks post the CLI's hook input to a small server in the app; a
//! [`HookTracker`] per session turns those inputs into [`Update`]s, which drive status,
//! attention items and notifications.
//! The user answers permissions, questions and plans in the terminal: every hook
//! response is empty ("no decision"), and a failed delivery doesn't block the agent.
//!
//! Shapes verified against CLI 2.1.339 (`tests/fixtures/hooks/hook-inputs.jsonl`).
//! `PermissionRequest` carries no `tool_use_id`, so it's paired with the tool's later
//! `PostToolUse` by tool name. `StopFailure`, `PostToolUseFailure` and
//! `PermissionDenied` weren't captured; only `hook_event_name` and `tool_name` are relied
//! on, and `error` is read if present.
//!
//! Interrupts and rejected prompts fire no hook. They're read from the conversation's
//! transcript ([`TranscriptTail`]): a rejection is a `tool_result` with
//! `toolDenialKind`, and a turn cut short ends with a user line
//! `[Request interrupted by user]` (or `… for tool use]`).
//!
//! The same server also serves the app's own MCP tools ([`crate::mcp`]) to the sessions
//! given any with [`HookReceiver::serve_tools`].

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::mcp::{self, Tool};
use crate::sessions::{PermissionRequest, Update, status};

/// The events the app listens to with `http` hooks. `SessionStart` doesn't allow them,
/// so it gets a command hook that posts with `curl` (hooks run in Git Bash, which has it).
const EVENTS: &[&str] = &[
    "UserPromptSubmit",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionDenied",
    "Stop",
    "StopFailure",
    "SessionEnd",
];

/// Seconds the CLI waits for the app; the app answers at once, so this only matters if
/// it's stuck.
const TIMEOUT_SECS: u64 = 5;

type Handler = Box<dyn FnMut(&Value) + Send>;

/// The tools served to each session that has any.
type ToolRoutes = Arc<Mutex<HashMap<String, Arc<Vec<Tool>>>>>;

/// The app's server for hooks and tools: one per app run, on a loopback port, reachable
/// only with a token made for this run. Clones share the server.
#[derive(Clone)]
pub struct HookReceiver {
    port: u16,
    token: String,
    dir: PathBuf,
    routes: Arc<Mutex<HashMap<String, Handler>>>,
    tools: ToolRoutes,
}

impl HookReceiver {
    /// Starts the server. Settings files go in `dir`.
    pub fn start(dir: PathBuf) -> AppResult<HookReceiver> {
        let server = tiny_http::Server::http("127.0.0.1:0")
            .map_err(|e| AppError::Invalid(format!("could not start the hook receiver: {e}")))?;
        let port = server
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .ok_or_else(|| AppError::Invalid("the hook receiver has no port".into()))?;
        let token = uuid::Uuid::new_v4().simple().to_string();
        let routes: Arc<Mutex<HashMap<String, Handler>>> = Arc::default();
        let tools = ToolRoutes::default();
        let (r, t, prefix) = (routes.clone(), tools.clone(), format!("/{token}/"));
        std::thread::spawn(move || {
            for mut request in server.incoming_requests() {
                let session = request.url().strip_prefix(&prefix).map(str::to_string);
                if let Some(id) = session.as_deref().and_then(|s| s.strip_suffix("/mcp")) {
                    let tools = t.lock().ok().and_then(|t| t.get(id).cloned());
                    // On its own thread: a tool may take a while, and hooks mustn't wait.
                    std::thread::spawn(move || answer_mcp(request, tools));
                    continue;
                }
                let code = match session {
                    Some(id) if *request.method() == tiny_http::Method::Post => {
                        let mut body = String::new();
                        let input = request
                            .as_reader()
                            .read_to_string(&mut body)
                            .ok()
                            .and_then(|_| serde_json::from_str::<Value>(&body).ok());
                        match input {
                            Some(input) => {
                                if let Ok(mut routes) = r.lock()
                                    && let Some(handle) = routes.get_mut(&id)
                                {
                                    handle(&input);
                                }
                                200
                            }
                            None => 400,
                        }
                    }
                    _ => 404,
                };
                // An empty 2xx is "no decision": the terminal asks the user as usual.
                let _ = request.respond(tiny_http::Response::empty(code));
            }
        });
        Ok(HookReceiver { port, token, dir, routes, tools })
    }

    /// Hook inputs for the session go to `handler`, in order, until [`Self::unregister`].
    pub fn register(&self, session_id: &str, handler: impl FnMut(&Value) + Send + 'static) {
        if let Ok(mut routes) = self.routes.lock() {
            routes.insert(session_id.to_string(), Box::new(handler));
        }
    }

    /// Serves `tools` to the session's agent (see `mcp.rs`), until [`Self::unregister`].
    pub fn serve_tools(&self, session_id: &str, tools: Vec<Tool>) {
        if let Ok(mut routes) = self.tools.lock() {
            routes.insert(session_id.to_string(), Arc::new(tools));
        }
    }

    pub fn unregister(&self, session_id: &str) {
        if let Ok(mut routes) = self.routes.lock() {
            routes.remove(session_id);
        }
        if let Ok(mut tools) = self.tools.lock() {
            tools.remove(session_id);
        }
    }

    fn url(&self, session_id: &str) -> String {
        format!("http://127.0.0.1:{}/{}/{session_id}", self.port, self.token)
    }

    /// Writes a file named for the session in the hooks folder and returns its path.
    fn write_file(&self, name: &str, contents: &Value) -> AppResult<PathBuf> {
        std::fs::create_dir_all(&self.dir)?;
        let path = self.dir.join(name);
        std::fs::write(&path, contents.to_string())?;
        Ok(path)
    }

    /// Writes the session's `--settings` file, allowing the tools in `allow` (permission
    /// rules such as `mcp__agent-studio__reply_to_review`), and returns its path.
    pub fn settings_file(&self, session_id: &str, allow: &[&str]) -> AppResult<PathBuf> {
        self.write_file(&format!("{session_id}.json"), &settings(&self.url(session_id), allow))
    }

    /// Writes the session's `--mcp-config` file, for the app's tools, and returns its path.
    pub fn mcp_config_file(&self, session_id: &str) -> AppResult<PathBuf> {
        let url = format!("{}/mcp", self.url(session_id));
        self.write_file(&format!("{session_id}.mcp.json"), &mcp::config(&url))
    }
}

/// Answers a session's MCP request: 404 when it's served no tools, and 405 for the GET
/// with which the CLI offers to listen for messages, as the app sends none.
fn answer_mcp(mut request: tiny_http::Request, tools: Option<Arc<Vec<Tool>>>) {
    let Some(tools) = tools else {
        let _ = request.respond(tiny_http::Response::empty(404));
        return;
    };
    if *request.method() != tiny_http::Method::Post {
        let _ = request.respond(tiny_http::Response::empty(405));
        return;
    }
    let mut body = String::new();
    if request.as_reader().read_to_string(&mut body).is_err() {
        let _ = request.respond(tiny_http::Response::empty(400));
        return;
    }
    let _ = match mcp::respond(&tools, &body) {
        Some(answer) => {
            let mut response = tiny_http::Response::from_string(answer.to_string());
            if let Ok(json) = tiny_http::Header::from_bytes("Content-Type", "application/json") {
                response.add_header(json);
            }
            request.respond(response)
        }
        None => request.respond(tiny_http::Response::empty(202)),
    };
}

/// The settings that send each of [`EVENTS`] to `url`, and allow the tools in `allow`
/// without a prompt. They add to the user's own hooks and permission rules.
fn settings(url: &str, allow: &[&str]) -> Value {
    let hook = json!([{ "hooks": [{ "type": "http", "url": url, "timeout": TIMEOUT_SECS }] }]);
    let mut hooks: serde_json::Map<String, Value> =
        EVENTS.iter().map(|e| (e.to_string(), hook.clone())).collect();
    // Its output would go into Claude's context, so the (empty) response is dropped.
    let post = format!(
        "curl -s -o /dev/null -m {TIMEOUT_SECS} -H 'Content-Type: application/json' --data-binary @- '{url}'"
    );
    hooks.insert(
        "SessionStart".into(),
        json!([{ "hooks": [{ "type": "command", "command": post, "timeout": TIMEOUT_SECS }] }]),
    );
    let mut settings = json!({ "hooks": hooks });
    if !allow.is_empty() {
        settings["permissions"] = json!({ "allow": allow });
    }
    settings
}

/// A prompt as the user's message: a terminal reports pasted text inside
/// `<pasted_content id="…">` lines, which are taken off.
pub fn unwrap_pasted(prompt: &str) -> String {
    let mut out = String::new();
    let mut rest = prompt;
    while let Some(start) = rest.find("<pasted_content id=\"") {
        let after = &rest[start + "<pasted_content id=\"".len()..];
        let Some(close) = after.find("\">") else { break };
        let id = &after[..close];
        let body = &after[close + 2..];
        let end_tag = format!("</pasted_content id=\"{id}\">");
        let Some(end) = body.find(&end_tag) else { break };
        out.push_str(&rest[..start]);
        let inner = &body[..end];
        let inner = inner.strip_prefix('\n').unwrap_or(inner);
        out.push_str(inner.strip_suffix('\n').unwrap_or(inner));
        rest = &body[end + end_tag.len()..];
    }
    out.push_str(rest);
    out
}

fn turn_ended(reply: Option<&str>) -> Update {
    Update::TurnEnded {
        reply: reply.map(str::to_string),
    }
}

/// A permission, question or plan waiting in the terminal.
struct Pending {
    request_id: String,
    tool_name: String,
    input: Value,
}

/// One session's view of its terminal agent, built from hook inputs.
#[derive(Default)]
pub struct HookTracker {
    pending: Vec<Pending>,
    mode: Option<String>,
    next_request: u64,
    /// A turn is running: from a prompt until it stops, fails or is interrupted.
    in_turn: bool,
    /// The agent has started and can take input (`SessionStart`, after any trust dialog).
    ready: bool,
    transcript: Option<PathBuf>,
    /// The Claude session ID of the conversation the terminal is in.
    conversation: Option<String>,
}

impl HookTracker {
    /// A tracker for a terminal launched into this conversation (its Claude session ID).
    pub fn for_conversation(claude_session_id: &str) -> HookTracker {
        HookTracker { conversation: Some(claude_session_id.to_string()), ..HookTracker::default() }
    }

    /// The updates a hook input means. `has_changes` decides, when a turn ends, between
    /// ready for review and idle.
    pub fn on_hook(&mut self, input: &Value, has_changes: &dyn Fn() -> bool) -> Vec<Update> {
        let mut updates = Vec::new();
        let field = |k: &str| input.get(k).and_then(Value::as_str);
        if let Some(mode) = field("permission_mode")
            && self.mode.as_deref() != Some(mode)
        {
            self.mode = Some(mode.to_string());
            updates.push(Update::Mode(mode.to_string()));
        }
        // `/clear` and `/resume` switch the terminal to another conversation; its
        // `SessionStart` (and every hook after it) carries the new ID and transcript.
        if let Some(path) = field("transcript_path") {
            self.transcript = Some(PathBuf::from(path));
        }
        if let Some(id) = field("session_id")
            && self.conversation.as_deref() != Some(id)
        {
            if self.conversation.is_some() {
                updates.push(Update::ConversationChanged(id.to_string()));
            }
            self.conversation = Some(id.to_string());
        }
        match field("hook_event_name").unwrap_or("") {
            "SessionStart" => self.ready = true,
            "UserPromptSubmit" => {
                self.in_turn = true;
                self.resolve_all(&mut updates);
                updates.push(Update::Status(self.working()));
                let text = unwrap_pasted(field("prompt").unwrap_or(""));
                updates.push(Update::TurnStarted { text });
            }
            "PermissionRequest" => {
                self.in_turn = true;
                self.next_request += 1;
                let request_id = format!("hook-{}", self.next_request);
                let tool_name = field("tool_name").unwrap_or("a tool").to_string();
                let tool_input = input.get("tool_input").cloned().unwrap_or(Value::Null);
                updates.push(Update::PermissionPending(PermissionRequest {
                    request_id: request_id.clone(),
                    tool_name: tool_name.clone(),
                    display_name: None,
                    input: tool_input.clone(),
                    description: None,
                    permission_suggestions: input
                        .get("permission_suggestions")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    tool_use_id: None,
                }));
                self.pending.push(Pending { request_id, tool_name, input: tool_input });
                updates.push(Update::Status(status::AWAITING_USER));
            }
            "PostToolUse" | "PostToolUseFailure" | "PermissionDenied" => {
                let tool = field("tool_name").unwrap_or("");
                let tool_input = input.get("tool_input").unwrap_or(&Value::Null);
                // The input can change on the way (a question's gains its answers), so
                // an exact match is preferred, then the oldest request for the tool.
                let at = self
                    .pending
                    .iter()
                    .position(|p| p.tool_name == tool && &p.input == tool_input)
                    .or_else(|| self.pending.iter().position(|p| p.tool_name == tool));
                if let Some(at) = at {
                    let p = self.pending.remove(at);
                    updates.push(Update::PermissionResolved { request_id: p.request_id });
                    if self.pending.is_empty() {
                        updates.push(Update::Status(self.working()));
                    }
                }
            }
            "Stop" => {
                self.in_turn = false;
                self.resolve_all(&mut updates);
                updates.push(turn_ended(field("last_assistant_message")));
                updates.push(Update::Status(at_rest(has_changes)));
            }
            "StopFailure" => {
                self.in_turn = false;
                self.resolve_all(&mut updates);
                updates.push(turn_ended(None));
                let error = field("error").unwrap_or("the API request failed");
                updates.push(Update::Status(status::ERROR));
                updates.push(Update::TurnFailed(format!("The agent's turn failed: {error}")));
            }
            "SessionEnd" => {
                self.ready = false;
                self.end_turn(&mut updates);
            }
            _ => {}
        }
        updates
    }

    /// A turn is running (or waiting on the user mid-turn).
    pub fn in_turn(&self) -> bool {
        self.in_turn
    }

    /// The agent has started and its input can take a message.
    pub fn ready(&self) -> bool {
        self.ready
    }

    /// The conversation's transcript, once a hook has named it.
    pub fn transcript_path(&self) -> Option<&Path> {
        self.transcript.as_deref()
    }

    /// The updates a new transcript line means: a rejected prompt is no longer waiting,
    /// and an interrupt ends the turn. Lines while no turn runs are ignored, so a late
    /// one can't end the next turn.
    pub fn on_transcript_line(&mut self, line: &Value, has_changes: &dyn Fn() -> bool) -> Vec<Update> {
        let mut updates = Vec::new();
        if !self.in_turn || line.get("type").and_then(Value::as_str) != Some("user") {
            return updates;
        }
        let content = line.pointer("/message/content").and_then(Value::as_array);
        let items = content.map(Vec::as_slice).unwrap_or_default();
        let interrupted = items.iter().any(|c| {
            c.get("type").and_then(Value::as_str) == Some("text")
                && c.get("text")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.starts_with("[Request interrupted by user"))
        });
        if interrupted {
            self.end_turn(&mut updates);
            updates.push(Update::Status(at_rest(has_changes)));
        } else if line.get("toolDenialKind").is_some() && !self.pending.is_empty() {
            // Rejected, perhaps with instructions: the turn may go on.
            self.resolve_all(&mut updates);
            updates.push(Update::Status(self.working()));
        }
        updates
    }

    /// The updates when the terminal's process has ended: nothing can still be waiting.
    /// A turn cut short ends at rest; an agent already at rest keeps its status, so
    /// ending it doesn't raise a review of changes the user has already seen.
    pub fn on_exit(&mut self, has_changes: &dyn Fn() -> bool) -> Vec<Update> {
        self.ready = false;
        let mut updates = Vec::new();
        let mid_turn = self.in_turn;
        self.end_turn(&mut updates);
        if mid_turn {
            updates.push(Update::Status(at_rest(has_changes)));
        }
        updates
    }

    /// Ends a turn cut short (interrupted, or the agent exited): nothing is waiting, and
    /// it has no final reply.
    fn end_turn(&mut self, updates: &mut Vec<Update>) {
        self.resolve_all(updates);
        if std::mem::take(&mut self.in_turn) {
            updates.push(turn_ended(None));
        }
    }

    fn resolve_all(&mut self, updates: &mut Vec<Update>) {
        updates.extend(
            self.pending
                .drain(..)
                .map(|p| Update::PermissionResolved { request_id: p.request_id }),
        );
    }

    fn working(&self) -> &'static str {
        if self.mode.as_deref() == Some("plan") {
            status::PLANNING
        } else {
            status::RUNNING
        }
    }
}

fn at_rest(has_changes: &dyn Fn() -> bool) -> &'static str {
    if has_changes() { status::NEEDS_REVIEW } else { status::IDLE }
}

/// Reads the lines added to a transcript since the last read. It starts at the end of
/// what's there when it's first read (the history is old news); a file that doesn't
/// exist yet is read from its start once it does.
#[derive(Default)]
pub struct TranscriptTail {
    path: Option<PathBuf>,
    offset: u64,
    partial: Vec<u8>,
}

impl TranscriptTail {
    pub fn read_new(&mut self, path: &Path) -> Vec<Value> {
        if self.path.as_deref() != Some(path) {
            self.path = Some(path.to_path_buf());
            self.offset = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            self.partial.clear();
            return Vec::new();
        }
        let Ok(mut file) = std::fs::File::open(path) else { return Vec::new() };
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            // Replaced or truncated: start again from its end.
            self.offset = len;
            self.partial.clear();
            return Vec::new();
        }
        let mut added = Vec::new();
        if file.seek(SeekFrom::Start(self.offset)).is_err() || file.read_to_end(&mut added).is_err() {
            return Vec::new();
        }
        self.offset += added.len() as u64;
        self.partial.extend_from_slice(&added);
        let Some(end) = self.partial.iter().rposition(|&b| b == b'\n') else { return Vec::new() };
        let complete: Vec<u8> = self.partial.drain(..=end).collect();
        String::from_utf8_lossy(&complete)
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect()
    }
}

/// Where the app keeps per-launch settings files.
pub fn settings_dir(app_data: &Path) -> PathBuf {
    app_data.join("hooks")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/hooks/hook-inputs.jsonl");

    fn inputs() -> Vec<Value> {
        FIXTURE.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// A short description of each update, for comparing sequences.
    fn describe(u: &Update) -> String {
        match u {
            Update::Status(s) => format!("status {s}"),
            Update::Mode(m) => format!("mode {m}"),
            Update::PermissionPending(r) => format!("pending {} {}", r.request_id, r.tool_name),
            Update::PermissionResolved { request_id } => format!("resolved {request_id}"),
            Update::TurnFailed(m) => format!("failed {m}"),
            Update::TurnStarted { text } => format!("started {}", text.len()),
            Update::ConversationChanged(id) => format!("conversation {id}"),
            Update::TurnEnded { reply } => match reply {
                Some(r) => format!("ended {}", r.len()),
                None => "ended -".into(),
            },
        }
    }

    fn run(tracker: &mut HookTracker, input: &Value, changes: bool) -> Vec<String> {
        tracker.on_hook(input, &|| changes).iter().map(describe).collect()
    }

    #[test]
    fn a_recorded_session_drives_status_and_attention() {
        let mut t = HookTracker::default();
        let all: Vec<String> = inputs().iter().flat_map(|i| run(&mut t, i, true)).collect();
        assert_eq!(
            all,
            [
                // First prompt: an edit that needs permission, then the turn ends.
                "mode default",
                "status RUNNING",
                "started 56",
                "pending hook-1 Edit",
                "status AWAITING_USER",
                "resolved hook-1",
                "status RUNNING",
                "ended 156",
                "status NEEDS_REVIEW",
                // A question, answered.
                "pending hook-2 AskUserQuestion",
                "status AWAITING_USER",
                "resolved hook-2",
                "status RUNNING",
                // Plan mode, up to the plan's approval; then `/exit`.
                "mode plan",
                "pending hook-3 ExitPlanMode",
                "status AWAITING_USER",
                "resolved hook-3",
                "ended -",
            ]
        );
        let pending = inputs()
            .into_iter()
            .find(|i| i["hook_event_name"] == "PermissionRequest")
            .unwrap();
        let mut t = HookTracker::default();
        let updates = t.on_hook(&pending, &|| false);
        let Some(Update::PermissionPending(req)) = updates.get(1) else { panic!("{updates:?}") };
        assert_eq!(req.input["file_path"], "C:\\work\\sandbox\\calc.py");
        assert_eq!(req.permission_suggestions[0]["mode"], "acceptEdits");
    }

    fn hook(event: &str, extra: Value) -> Value {
        let mut v = json!({ "hook_event_name": event, "permission_mode": "default" });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v
    }

    #[test]
    fn a_turn_without_changes_ends_idle_and_the_process_exit_clears_requests() {
        let mut t = HookTracker::default();
        run(&mut t, &hook("UserPromptSubmit", json!({})), false);
        assert_eq!(run(&mut t, &hook("Stop", json!({})), false), ["ended -", "status IDLE"]);
        run(&mut t, &hook("PermissionRequest", json!({ "tool_name": "Bash" })), false);
        let exit: Vec<String> = t.on_exit(&|| true).iter().map(describe).collect();
        assert_eq!(exit, ["resolved hook-1", "ended -", "status NEEDS_REVIEW"]);
    }

    #[test]
    fn ending_an_agent_at_rest_keeps_its_status() {
        let mut t = HookTracker::default();
        assert!(t.on_exit(&|| true).is_empty(), "before any turn");
        run(&mut t, &hook("UserPromptSubmit", json!({})), false);
        run(&mut t, &hook("Stop", json!({})), false);
        assert!(t.on_exit(&|| true).is_empty(), "after a turn");
    }

    #[test]
    fn a_rejected_request_is_cleared_by_the_next_prompt() {
        // A rejection fires no hook; the user's next message shows it's over.
        let mut t = HookTracker::default();
        run(&mut t, &hook("PermissionRequest", json!({ "tool_name": "Bash" })), false);
        assert_eq!(
            run(&mut t, &hook("UserPromptSubmit", json!({})), false),
            ["resolved hook-1", "status RUNNING", "started 0"]
        );
    }

    #[test]
    fn requests_resolve_by_tool_and_the_turn_resumes_when_none_wait() {
        let mut t = HookTracker::default();
        let bash = |cmd: &str| json!({ "tool_name": "Bash", "tool_input": { "command": cmd } });
        run(&mut t, &hook("PermissionRequest", bash("a")), false);
        run(&mut t, &hook("PermissionRequest", bash("b")), false);
        assert_eq!(run(&mut t, &hook("PostToolUse", bash("b")), false), ["resolved hook-2"]);
        assert!(run(&mut t, &hook("PostToolUse", json!({ "tool_name": "Read" })), false).is_empty());
        assert_eq!(
            run(&mut t, &hook("PermissionDenied", bash("changed")), false),
            ["resolved hook-1", "status RUNNING"]
        );
    }

    #[test]
    fn a_failed_turn_is_an_error() {
        let mut t = HookTracker::default();
        let out = run(&mut t, &hook("StopFailure", json!({ "error": "rate_limit" })), false);
        assert_eq!(
            out,
            [
                "mode default",
                "ended -",
                "status ERROR",
                "failed The agent's turn failed: rate_limit"
            ]
        );
        let unknown = run(&mut t, &json!({ "hook_event_name": "SomethingNew" }), false);
        assert!(unknown.is_empty());
    }

    const TRANSCRIPT: &str = include_str!("../tests/fixtures/hooks/transcript-excerpt.jsonl");

    fn transcript_line(pred: impl Fn(&Value) -> bool) -> Value {
        TRANSCRIPT
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find(|v| pred(v))
            .unwrap()
    }

    fn interrupt_line() -> Value {
        transcript_line(|v| v.get("interruptedMessageId").is_some())
    }

    fn rejection_line() -> Value {
        transcript_line(|v| v.get("toolDenialKind").is_some())
    }

    fn on_line(t: &mut HookTracker, line: &Value, changes: bool) -> Vec<String> {
        t.on_transcript_line(line, &|| changes).iter().map(describe).collect()
    }

    #[test]
    fn an_interrupt_in_the_transcript_ends_the_turn() {
        let mut t = HookTracker::default();
        assert!(on_line(&mut t, &interrupt_line(), true).is_empty(), "no turn running");
        run(&mut t, &hook("UserPromptSubmit", json!({ "transcript_path": "C:\\t.jsonl" })), false);
        assert_eq!(t.transcript_path(), Some(Path::new("C:\\t.jsonl")));
        run(&mut t, &hook("PermissionRequest", json!({ "tool_name": "Bash" })), false);
        assert_eq!(
            on_line(&mut t, &interrupt_line(), true),
            ["resolved hook-1", "ended -", "status NEEDS_REVIEW"]
        );
        assert!(on_line(&mut t, &interrupt_line(), true).is_empty(), "already over");
    }

    #[test]
    fn a_rejection_in_the_transcript_clears_the_request_and_the_turn_may_go_on() {
        let mut t = HookTracker::default();
        run(&mut t, &hook("UserPromptSubmit", json!({})), false);
        assert!(on_line(&mut t, &rejection_line(), false).is_empty(), "nothing was waiting");
        run(&mut t, &hook("PermissionRequest", json!({ "tool_name": "ExitPlanMode" })), false);
        assert_eq!(on_line(&mut t, &rejection_line(), false), ["resolved hook-1", "status RUNNING"]);
        // The recorded rejection was followed by the interrupt line.
        let after_rejection = TRANSCRIPT
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .skip_while(|v| v.get("toolDenialKind").is_none())
            .nth(1)
            .unwrap();
        assert_eq!(on_line(&mut t, &after_rejection, false), ["ended -", "status IDLE"]);
    }

    #[test]
    fn other_transcript_lines_change_nothing() {
        let mut t = HookTracker::default();
        run(&mut t, &hook("UserPromptSubmit", json!({})), false);
        let quiet: Vec<String> = TRANSCRIPT
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v.get("interruptedMessageId").is_none() && v.get("toolDenialKind").is_none())
            .filter(|v| !v.to_string().contains("[Request interrupted by user"))
            .flat_map(|v| on_line(&mut t, &v, false))
            .collect();
        assert!(quiet.is_empty(), "{quiet:?}");
    }

    #[test]
    fn the_tail_reads_only_complete_new_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let mut tail = TranscriptTail::default();
        assert!(tail.read_new(&path).is_empty(), "not there yet");
        std::fs::write(&path, "{\"a\":1}\n").unwrap();
        assert_eq!(tail.read_new(&path), [json!({ "a": 1 })], "created later: read from the start");

        let mut tail = TranscriptTail::default();
        assert!(tail.read_new(&path).is_empty(), "existing history is skipped");
        let append = |s: &str| {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
            f.write_all(s.as_bytes()).unwrap();
        };
        append("{\"b\":2}\n{\"c\":");
        assert_eq!(tail.read_new(&path), [json!({ "b": 2 })]);
        append("3}\nnot json\n");
        assert_eq!(tail.read_new(&path), [json!({ "c": 3 })]);
        assert!(tail.read_new(&path).is_empty());
        std::fs::write(&path, "").unwrap();
        assert!(tail.read_new(&path).is_empty(), "truncated");
        append("{\"d\":4}\n");
        assert_eq!(tail.read_new(&path), [json!({ "d": 4 })]);
    }

    #[test]
    fn settings_send_every_event_to_the_app_without_a_shell() {
        let s = settings("http://127.0.0.1:1/t/s", &[]);
        for e in EVENTS {
            let h = &s["hooks"][e][0]["hooks"][0];
            assert_eq!(h["type"], "http");
            assert_eq!(h["url"], "http://127.0.0.1:1/t/s");
        }
        // http isn't allowed on SessionStart: a command posts it instead.
        let start = &s["hooks"]["SessionStart"][0]["hooks"][0];
        assert_eq!(start["type"], "command");
        let command = start["command"].as_str().unwrap();
        assert!(command.starts_with("curl ") && command.contains("@- 'http://127.0.0.1:1/t/s'"));
        assert!(command.contains("-o /dev/null"), "its output would reach Claude");
        assert!(s.get("permissions").is_none(), "nothing allowed unless asked");
    }

    #[test]
    fn settings_allow_the_tools_they_are_given() {
        let s = settings("http://127.0.0.1:1/t/s", &["mcp__agent-studio__reply_to_review"]);
        assert_eq!(s["permissions"], json!({ "allow": ["mcp__agent-studio__reply_to_review"] }));
        assert!(s["hooks"]["Stop"].is_array(), "the hooks are still there");
    }

    #[test]
    fn pasted_prompts_are_unwrapped() {
        let review = TRANSCRIPT
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .find_map(|v| v.pointer("/message/content")?.as_str().filter(|c| c.contains("<pasted_content")).map(str::to_string))
            .unwrap();
        let text = unwrap_pasted(&review);
        assert!(text.trim_start().starts_with("[CODE REVIEW from Agent Studio]"), "{text:?}");
        assert!(text.trim_end().ends_with("Write anything else before the block."));
        assert!(!text.contains("pasted_content"));
        assert_eq!(unwrap_pasted("typed only"), "typed only");
        assert_eq!(
            unwrap_pasted("a <pasted_content id=\"1\">
x
</pasted_content id=\"1\"> b"),
            "a x b"
        );
        assert_eq!(unwrap_pasted("<pasted_content id=\"1\">unclosed"), "<pasted_content id=\"1\">unclosed");
    }

    const CLEAR_AND_RESUME: &str = include_str!("../tests/fixtures/hooks/clear-and-resume.jsonl");

    #[test]
    fn clear_and_resume_switch_the_conversation_and_its_transcript() {
        // Recorded: start in A, `/clear` into B, `/resume` back to A, `/exit`.
        let (a, b) = ("11111111-2222-4333-8444-555555555503", "11111111-2222-4333-8444-555555555504");
        let transcript = |id: &str| format!("C:\\Users\\USER\\.claude\\projects\\C--work-sandbox\\{id}.jsonl");
        let mut t = HookTracker::for_conversation(a);
        let mut seen = Vec::new();
        for line in CLEAR_AND_RESUME.lines().filter(|l| !l.trim().is_empty()) {
            let input: Value = serde_json::from_str(line).unwrap();
            let out = run(&mut t, &input, false);
            let event = input["hook_event_name"].as_str().unwrap();
            let id = input["session_id"].as_str().unwrap();
            seen.extend(out.into_iter().filter(|u| u.starts_with("conversation")));
            if event != "SessionEnd" {
                assert!(t.ready(), "{event}: ready again at once");
                assert_eq!(t.transcript_path(), Some(Path::new(&transcript(id))), "{event} in {id}");
            }
        }
        assert_eq!(seen, [format!("conversation {b}"), format!("conversation {a}")]);
    }

    #[test]
    fn the_first_conversation_seen_is_the_one_launched() {
        let mut t = HookTracker::default();
        let start = json!({ "hook_event_name": "SessionStart", "session_id": "x" });
        assert!(run(&mut t, &start, false).is_empty());
        let other = json!({ "hook_event_name": "SessionStart", "session_id": "y" });
        assert_eq!(run(&mut t, &other, false), ["conversation y"]);
    }

    #[test]
    fn readiness_follows_the_session_start_and_end() {
        let mut t = HookTracker::default();
        assert!(!t.ready());
        assert!(run(&mut t, &json!({ "hook_event_name": "SessionStart" }), false).is_empty());
        assert!(t.ready() && !t.in_turn());
        run(&mut t, &hook("UserPromptSubmit", json!({})), false);
        assert!(t.in_turn());
        run(&mut t, &hook("SessionEnd", json!({})), false);
        assert!(!t.ready() && !t.in_turn());
    }

    /// Sends one request and returns the status and the whole response.
    fn send(method: &str, url: &str, body: &str) -> (u16, String) {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut s = std::net::TcpStream::connect(host).unwrap();
        use std::io::Write;
        write!(
            s,
            "{method} /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut response = String::new();
        s.read_to_string(&mut response).unwrap();
        (response[9..12].parse().unwrap(), response)
    }

    #[test]
    fn tools_are_served_to_their_session_without_holding_up_hooks() {
        let dir = tempfile::tempdir().unwrap();
        let r = HookReceiver::start(dir.path().to_path_buf()).unwrap();
        let (started_tx, started) = std::sync::mpsc::channel();
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let (started_tx, wait) = (Mutex::new(started_tx), Mutex::new(wait));
        r.serve_tools(
            "pm",
            vec![Tool {
                name: "slow",
                description: "d",
                input_schema: json!({ "type": "object" }),
                call: Box::new(move |_| {
                    let _ = started_tx.lock().unwrap().send(());
                    let _ = wait.lock().unwrap().recv_timeout(std::time::Duration::from_secs(10));
                    Ok("done".into())
                }),
            }],
        );
        let written: Value =
            serde_json::from_str(&std::fs::read_to_string(r.mcp_config_file("pm").unwrap()).unwrap()).unwrap();
        let server = &written["mcpServers"]["agent-studio"];
        assert_eq!(server["type"], "http");
        let url = server["url"].as_str().unwrap().to_string();

        let call = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"slow"}}"#;
        let slow = {
            let url = url.clone();
            std::thread::spawn(move || send("POST", &url, call))
        };
        started.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let (hook_tx, hooked) = std::sync::mpsc::channel();
        r.register("pm", move |_| {
            let _ = hook_tx.send(());
        });
        assert_eq!(send("POST", url.strip_suffix("/mcp").unwrap(), "{}").0, 200);
        assert!(hooked.try_recv().is_ok(), "the hook was handled");
        assert!(!slow.is_finished(), "while the tool was still running");
        release.send(()).unwrap();
        let (code, response) = slow.join().unwrap();
        assert_eq!(code, 200);
        assert!(response.contains("application/json") && response.contains("done"), "{response}");

        assert_eq!(send("POST", &url, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).0, 202);
        assert_eq!(send("GET", &url, "").0, 405);
        assert_eq!(send("POST", &url.replace(&r.token, "nope"), call).0, 404);
        assert_eq!(send("POST", &url.replace("/pm/", "/feature/"), call).0, 404, "a session without tools");
        r.unregister("pm");
        assert_eq!(send("POST", &url, call).0, 404, "after the agent ended");
    }

    #[test]
    fn the_receiver_routes_inputs_by_session_and_needs_the_token() {
        let dir = tempfile::tempdir().unwrap();
        let r = HookReceiver::start(dir.path().to_path_buf()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        r.register("s1", move |v| {
            let _ = tx.lock().unwrap().send(v.clone());
        });
        let path = r.settings_file("s1", &[]).unwrap();
        let written: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let url = written["hooks"]["Stop"][0]["hooks"][0]["url"].as_str().unwrap().to_string();

        let post = |url: &str, body: &str| send("POST", url, body).0;
        assert_eq!(post(&url, r#"{"hook_event_name":"Stop"}"#), 200);
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(got["hook_event_name"], "Stop");

        let wrong_token = url.replace(&r.token, "nope");
        assert_eq!(post(&wrong_token, "{}"), 404);
        assert_eq!(post(&url, "not json"), 400);
        r.unregister("s1");
        assert_eq!(post(&url, "{}"), 200, "an ended session's late hook is ignored");
        assert!(rx.try_recv().is_err());
    }
}
