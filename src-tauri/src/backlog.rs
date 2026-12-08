//! A repository's backlog, read and edited through the drbacklog MCP server.
//!
//! The app starts the installed `drbacklog` for each operation, with the repository's
//! main checkout as its project folder, speaks MCP to it over stdio (one JSON-RPC
//! message per line), and closes it. drbacklog owns the backlog file's format; the app
//! only uses its tools. The message shapes are the ones recorded from drbacklog 0.9.0 in
//! `tests/fixtures/drbacklog`.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::error::{AppError, AppResult};
use crate::git;
use crate::launch::{self, Program};

/// How long to wait for drbacklog to answer one request.
const TIMEOUT: Duration = Duration::from_secs(15);
const PROTOCOL_VERSION: &str = "2025-06-18";

const NOT_INSTALLED: &str = "could not find drbacklog on PATH. Install it \
    (npm install -g drbacklog), or check that `drbacklog` runs in a terminal.";
const TOO_OLD: &str = "the installed drbacklog is too old to show the backlog \
    (it needs 0.9.0 or later). Run `drbacklog update` and try again.";

/// The backlog, as `get_backlog_data` returns it.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BacklogData {
    /// The backlog file's absolute path.
    pub file: String,
    pub title: String,
    /// In the file's order.
    pub tasks: Vec<Task>,
    pub epics: Vec<Epic>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// `TODO`, `DONE` or `CLOSED`.
    pub status: String,
    /// `YYYY-MM-DD`; empty when a hand-edited task has none.
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub resolution: Option<String>,
    /// `HIGH`, `MEDIUM` or `LOW`; none when nobody has triaged the task.
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub epic_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Epic {
    pub id: u64,
    pub title: String,
    #[serde(default)]
    pub description: String,
}

/// What loading a repository's backlog found.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Backlog {
    Loaded { data: BacklogData },
    /// drbacklog won't pick a file: several backlogs were found and none is configured
    /// (`active` is none), or the file it resolved to doesn't exist. `candidates` lists
    /// the backlog files found that have tasks; `message` is drbacklog's explanation.
    Unresolved { message: String, active: Option<String>, candidates: Vec<String> },
}

/// What a tool call returned.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolResult {
    /// The text content, joined by newlines.
    pub text: String,
    pub is_error: bool,
    pub structured: Option<Value>,
}

/// The MCP client side: writes requests and waits for the answer with the same id.
pub struct Client<W: Write> {
    writer: W,
    lines: Receiver<String>,
    next_id: u64,
    timeout: Duration,
}

impl<W: Write> Client<W> {
    /// `lines` carries the server's output, one line per message.
    pub fn new(writer: W, lines: Receiver<String>, timeout: Duration) -> Self {
        Client { writer, lines, next_id: 1, timeout }
    }

    fn send(&mut self, msg: &Value) -> AppResult<()> {
        writeln!(self.writer, "{msg}")?;
        self.writer.flush()?;
        Ok(())
    }

    fn request(&mut self, method: &str, params: Value) -> AppResult<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        loop {
            let line = match self.lines.recv_timeout(self.timeout) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => return Err(invalid("drbacklog didn't answer in time")),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(invalid("drbacklog stopped before answering"))
                }
            };
            // Notifications, answers to other requests and anything that isn't JSON are
            // skipped.
            let Ok(msg) = serde_json::from_str::<Value>(&line) else { continue };
            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(err) = msg.get("error") {
                let text = err.get("message").and_then(Value::as_str).unwrap_or("unknown error");
                return Err(invalid(format!("drbacklog: {text}")));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    /// The MCP handshake: `initialize`, then the `initialized` notification.
    pub fn initialize(&mut self) -> AppResult<()> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": { "name": "agent-studio", "version": env!("CARGO_PKG_VERSION") },
            }),
        )?;
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
    }

    /// Calls a tool. A tool that fails comes back as a result with `is_error` set.
    pub fn call(&mut self, name: &str, args: Value) -> AppResult<ToolResult> {
        let r = self.request("tools/call", json!({ "name": name, "arguments": args }))?;
        let text = r
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|c| c.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|c| c.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(ToolResult {
            text,
            is_error: r.get("isError").and_then(Value::as_bool).unwrap_or(false),
            structured: r.get("structuredContent").filter(|v| v.is_object()).cloned(),
        })
    }
}

/// Reads the backlog. When drbacklog can't tell which file is the backlog, asks it which
/// files it found instead.
pub fn load<W: Write>(client: &mut Client<W>) -> AppResult<Backlog> {
    let r = client.call("get_backlog_data", json!({}))?;
    if !r.is_error {
        let data = r.structured.as_ref().and_then(parse_data);
        return data
            .map(|data| Backlog::Loaded { data })
            .ok_or_else(|| invalid("drbacklog returned a backlog the app couldn't read"));
    }
    if r.text.contains("get_backlog_data not found") {
        return Err(invalid(TOO_OLD));
    }
    let files = client.call("list_backlog_files", json!({}))?.structured.unwrap_or_default();
    let candidates = files
        .get("candidates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().map(String::from))
        .collect();
    Ok(Backlog::Unresolved {
        message: r.text,
        active: files.get("active").and_then(Value::as_str).map(String::from),
        candidates,
    })
}

/// Makes `file` the repository's backlog, then reads it. drbacklog records the choice in
/// `.drbacklog.json` in the project folder. With `create`, a missing file is started as
/// an empty backlog; without it, a missing file is refused.
pub fn choose<W: Write>(client: &mut Client<W>, file: &str, create: bool) -> AppResult<Backlog> {
    let mut args = json!({ "file": file });
    if create {
        args["create"] = json!(true);
    }
    let r = client.call("set_backlog_file", args)?;
    if r.is_error {
        return Err(invalid(r.text));
    }
    load(client)
}

/// Parses `get_backlog_data`'s structured content. A task or epic that doesn't parse is
/// skipped rather than failing the whole backlog.
fn parse_data(v: &Value) -> Option<BacklogData> {
    fn list<T: for<'de> Deserialize<'de>>(v: Option<&Value>) -> Vec<T> {
        v.and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| serde_json::from_value(item.clone()).ok())
            .collect()
    }
    Some(BacklogData {
        file: v.get("file")?.as_str()?.to_string(),
        title: v.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
        tasks: list(v.get("tasks")),
        epics: list(v.get("epics")),
    })
}

/// A running drbacklog. Dropping it closes its input, which ends it.
pub struct Server {
    child: Child,
    client: Option<Client<ChildStdin>>,
}

impl Server {
    /// Starts drbacklog with `project` as its project folder and does the handshake.
    pub fn start(program: &Program, project: &Path) -> AppResult<Server> {
        let mut cmd = match program {
            Program::Exe(path) => Command::new(path),
            Program::CmdShim(path) => {
                let mut c = Command::new("cmd");
                c.arg("/C").arg(path);
                c
            }
        };
        cmd.current_dir(project)
            .env("CLAUDE_PROJECT_DIR", project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        git::hide_console_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| invalid(format!("could not start drbacklog: {e}")))?;
        let (stdin, stdout) = match (child.stdin.take(), child.stdout.take()) {
            (Some(i), Some(o)) => (i, o),
            _ => return Err(invalid("could not connect to drbacklog")),
        };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut server = Server { child, client: Some(Client::new(stdin, rx, TIMEOUT)) };
        server.client().initialize()?;
        Ok(server)
    }

    pub fn client(&mut self) -> &mut Client<ChildStdin> {
        self.client.as_mut().expect("the client lives until the server is dropped")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Closing its input ends drbacklog; give it a moment, then make sure.
        self.client = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Starts drbacklog for `project`, runs `f` with its client, and closes it.
pub fn with_server<T>(
    project: &Path,
    f: impl FnOnce(&mut Client<ChildStdin>) -> AppResult<T>,
) -> AppResult<T> {
    let program = launch::find_on_path("drbacklog", std::env::var_os("PATH").as_deref())
        .ok_or_else(|| invalid(NOT_INSTALLED))?;
    let mut server = Server::start(&program, project)?;
    f(server.client())
}

fn invalid(msg: impl Into<String>) -> AppError {
    AppError::Invalid(msg.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A recorded exchange: `>` lines are what the client sent, `<` lines the answers.
    struct Recording {
        sent: Vec<Value>,
        received: Vec<String>,
    }

    fn recording(log: &str) -> Recording {
        let mut r = Recording { sent: vec![], received: vec![] };
        for line in log.lines() {
            if let Some(out) = line.strip_prefix("> ") {
                r.sent.push(serde_json::from_str(out).unwrap());
            } else if let Some(answer) = line.strip_prefix("< ") {
                r.received.push(answer.to_string());
            }
        }
        r
    }

    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Sink {
        fn messages(&self) -> Vec<Value> {
            let bytes = self.0.lock().unwrap();
            String::from_utf8_lossy(&bytes).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
        }
    }

    /// A client whose server answers with `lines`, already queued.
    fn replay(lines: &[String]) -> (Client<Sink>, Sink) {
        let (tx, rx) = mpsc::channel();
        for l in lines {
            tx.send(l.clone()).unwrap();
        }
        let sink = Sink::default();
        (Client::new(sink.clone(), rx, Duration::from_millis(200)), sink)
    }

    #[test]
    fn a_backlog_is_read_as_data() {
        let rec = recording(include_str!("../tests/fixtures/drbacklog/one-backlog.txt"));
        let (mut client, sink) = replay(&rec.received);
        client.initialize().unwrap();
        let Backlog::Loaded { data } = load(&mut client).unwrap() else { panic!("not loaded") };
        assert_eq!(data.file, r"C:\repo\backlog.md");
        assert_eq!(data.title, "DrBacklog");
        assert_eq!(data.epics, vec![Epic { id: 1, title: "Login".into(), description: "Sign-in work.".into() }]);
        assert_eq!(data.tasks.len(), 2);
        let oauth = &data.tasks[0];
        assert_eq!((oauth.id, oauth.title.as_str(), oauth.status.as_str()), (1, "Add OAuth", "TODO"));
        assert_eq!(oauth.priority.as_deref(), Some("HIGH"));
        assert_eq!(oauth.epic_id, Some(1));
        assert_eq!(oauth.resolution, None);
        let done = &data.tasks[1];
        assert_eq!(done.status, "DONE");
        assert_eq!(done.resolution.as_deref(), Some("Raised the limit."));
        assert_eq!((done.priority.clone(), done.epic_id), (None, None));

        // The rest of the recording: a tool error comes back as a result.
        let files = client.call("list_backlog_files", json!({})).unwrap();
        assert!(!files.is_error);
        let missing = client.call("update_task", json!({ "id": 999, "field": "title", "value": "x" })).unwrap();
        assert_eq!((missing.is_error, missing.text.as_str()), (true, "No task #999 found."));
        assert!(client.call("no_such_tool", json!({})).unwrap().is_error);

        // What the client sent matches what drbacklog was sent when it was recorded
        // (apart from the app's version).
        let sent: Vec<Value> = sink.messages().iter().map(without_version).collect();
        let expected: Vec<Value> = rec.sent.iter().map(without_version).collect();
        assert_eq!(sent, expected);
    }

    fn without_version(v: &Value) -> Value {
        let mut v = v.clone();
        if let Some(info) = v.pointer_mut("/params/clientInfo/version") {
            *info = json!("x");
        }
        v
    }

    #[test]
    fn several_backlogs_and_none_chosen_is_unresolved() {
        let rec = recording(include_str!("../tests/fixtures/drbacklog/ambiguous.txt"));
        let (mut client, sink) = replay(&rec.received);
        client.initialize().unwrap();
        let Backlog::Unresolved { message, active, candidates } = load(&mut client).unwrap() else {
            panic!("not unresolved")
        };
        assert!(message.starts_with("Multiple backlog files were found"));
        assert_eq!(active, None);
        assert_eq!(candidates, vec![r"C:\repo\a\backlog.md".to_string(), r"C:\repo\b\backlog.md".to_string()]);
        assert_eq!(sink.messages().len(), rec.sent.len());
    }

    #[test]
    fn a_missing_backlog_is_unresolved_with_its_path() {
        let rec = recording(include_str!("../tests/fixtures/drbacklog/missing.txt"));
        let (mut client, _) = replay(&rec.received);
        client.initialize().unwrap();
        let Backlog::Unresolved { message, active, candidates } = load(&mut client).unwrap() else {
            panic!("not unresolved")
        };
        assert!(message.starts_with("No backlog file exists"));
        assert_eq!(active.as_deref(), Some(r"C:\repo\backlog.md"));
        assert!(candidates.is_empty());
    }

    #[test]
    fn choosing_a_backlog_file_reads_it_and_a_missing_one_is_refused() {
        let rec = recording(include_str!("../tests/fixtures/drbacklog/choose.txt"));
        let (mut client, sink) = replay(&rec.received);
        client.initialize().unwrap();
        let err = choose(&mut client, r"C:\repo\nope.md", false).unwrap_err().to_string();
        assert!(err.contains("does not exist"), "{err}");
        let Backlog::Loaded { data } = choose(&mut client, r"C:\repo\b\backlog.md", false).unwrap() else {
            panic!("not loaded")
        };
        assert_eq!(data.file, r"C:\repo\b\backlog.md");
        assert_eq!(data.tasks[0].title, "Task in b");
        let sent: Vec<Value> = sink.messages().iter().map(without_version).collect();
        assert_eq!(sent, rec.sent.iter().map(without_version).collect::<Vec<_>>());
    }

    #[test]
    fn a_new_backlog_can_be_created() {
        let rec = recording(include_str!("../tests/fixtures/drbacklog/create.txt"));
        let (mut client, sink) = replay(&rec.received);
        client.initialize().unwrap();
        let Backlog::Loaded { data } = choose(&mut client, r"C:\repo\backlog.md", true).unwrap() else {
            panic!("not loaded")
        };
        assert!(data.tasks.is_empty());
        let sent: Vec<Value> = sink.messages().iter().map(without_version).collect();
        assert_eq!(sent, rec.sent.iter().map(without_version).collect::<Vec<_>>());
    }

    #[test]
    fn an_older_drbacklog_asks_for_an_update() {
        // As drbacklog answers a tool it doesn't have (recorded with `no_such_tool`).
        let rec = recording(include_str!("../tests/fixtures/drbacklog/one-backlog.txt"));
        let lines = [
            rec.received[0].clone(),
            r#"{"result":{"content":[{"type":"text","text":"MCP error -32602: Tool get_backlog_data not found"}],"isError":true},"jsonrpc":"2.0","id":2}"#.to_string(),
        ];
        let (mut client, _) = replay(&lines);
        client.initialize().unwrap();
        let err = load(&mut client).unwrap_err().to_string();
        assert!(err.contains("drbacklog update"), "{err}");
    }

    #[test]
    fn unknown_lines_and_unreadable_tasks_are_skipped() {
        let lines = [
            "drbacklog says hello".to_string(),
            r#"{"jsonrpc":"2.0","method":"notifications/message","params":{}}"#.to_string(),
            r#"{"jsonrpc":"2.0","id":99,"result":{}}"#.to_string(),
            json!({ "jsonrpc": "2.0", "id": 1, "result": {
                "content": [{ "type": "text", "text": "2 tasks" }],
                "structuredContent": {
                    "file": "C:/repo/backlog.md", "title": "B", "newField": true,
                    "tasks": [
                        { "id": 1, "title": "Good", "status": "TODO", "created": "", "extra": 1 },
                        { "title": "No id", "status": "TODO" },
                    ],
                },
            }})
            .to_string(),
        ];
        let (mut client, _) = replay(&lines);
        let Backlog::Loaded { data } = load(&mut client).unwrap() else { panic!("not loaded") };
        assert_eq!(data.tasks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Good"]);
        assert!(data.epics.is_empty());
    }

    #[test]
    fn a_server_that_stops_or_stalls_is_an_error() {
        let (tx, rx) = mpsc::channel::<String>();
        drop(tx);
        let mut client = Client::new(Sink::default(), rx, Duration::from_millis(50));
        assert!(client.initialize().unwrap_err().to_string().contains("stopped"));

        let (_tx, rx) = mpsc::channel::<String>();
        let mut client = Client::new(Sink::default(), rx, Duration::from_millis(50));
        assert!(client.initialize().unwrap_err().to_string().contains("in time"));
    }

    /// Runs the installed drbacklog in a throwaway folder. Not part of the normal run:
    /// `cargo test backlog -- --ignored`.
    #[test]
    #[ignore]
    fn the_installed_drbacklog_answers() {
        let dir = tempfile::tempdir().unwrap();
        let created = with_server(dir.path(), |c| {
            c.call("set_backlog_file", json!({ "file": "backlog.md", "create": true }))?;
            c.call("add_task", json!({ "title": "First", "description": "x" }))
        })
        .unwrap();
        assert!(!created.is_error, "{}", created.text);
        let Backlog::Loaded { data } = with_server(dir.path(), load).unwrap() else { panic!("not loaded") };
        assert_eq!(data.tasks.len(), 1);
        assert_eq!(data.tasks[0].title, "First");
    }
}
