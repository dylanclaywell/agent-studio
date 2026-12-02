//! A connection to one running CLI process: the only path for writing to its stdin,
//! a reader thread that parses its stdout into events, and the startup handshake.
//!
//! The streams are abstract so tests can replay recorded output instead of spawning
//! the real CLI. Turn tracking, queuing and status live in the session controller,
//! which owns the connection; this layer only moves lines.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Command};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::protocol::{self, ControlResponse, Event, ParsedLine};

/// How many stderr lines to keep for error messages.
const STDERR_LINES: usize = 50;

pub enum Recv {
    Line(ParsedLine),
    Timeout,
    /// stdout ended: the process exited or closed its output.
    Closed,
}

pub struct Connection {
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    lines: Receiver<ParsedLine>,
    /// Lines read while waiting for something else (e.g. during the handshake).
    pending: VecDeque<ParsedLine>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    child: Option<Child>,
    next_request: u64,
}

impl Connection {
    /// Starts the command (built by `launch::command`, with piped stdio).
    pub fn spawn(mut cmd: Command) -> AppResult<Connection> {
        let mut child = cmd.spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| missing("stdin"))?;
        let stdout = child.stdout.take().ok_or_else(|| missing("stdout"))?;
        let stderr = child.stderr.take();
        let mut conn = Connection::from_streams(Box::new(stdin), Box::new(stdout));
        if let Some(stderr) = stderr {
            let tail = conn.stderr_tail.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let mut t = tail.lock().unwrap_or_else(|e| e.into_inner());
                    if t.len() == STDERR_LINES {
                        t.pop_front();
                    }
                    t.push_back(line);
                }
            });
        }
        conn.child = Some(child);
        Ok(conn)
    }

    /// A connection over arbitrary streams, with no child process.
    pub fn from_streams(writer: Box<dyn Write + Send>, reader: Box<dyn Read + Send>) -> Connection {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(reader).lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                if tx.send(protocol::parse_line(&line)).is_err() {
                    break;
                }
            }
        });
        Connection {
            writer: Mutex::new(Some(writer)),
            lines: rx,
            pending: VecDeque::new(),
            stderr_tail: Arc::new(Mutex::new(VecDeque::new())),
            child: None,
            next_request: 0,
        }
    }

    /// Writes one line (a message built by `protocol`) to the CLI.
    pub fn send(&self, line: &str) -> AppResult<()> {
        let mut guard = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let w = guard
            .as_mut()
            .ok_or_else(|| AppError::Invalid("the session's input is closed".into()))?;
        w.write_all(line.as_bytes())?;
        w.write_all(b"\n")?;
        w.flush()?;
        Ok(())
    }

    /// A request id unique within this connection.
    pub fn next_request_id(&mut self) -> String {
        self.next_request += 1;
        format!("as-{}", self.next_request)
    }

    pub fn recv_timeout(&mut self, timeout: Duration) -> Recv {
        if let Some(line) = self.pending.pop_front() {
            return Recv::Line(line);
        }
        match self.lines.recv_timeout(timeout) {
            Ok(line) => Recv::Line(line),
            Err(RecvTimeoutError::Timeout) => Recv::Timeout,
            Err(RecvTimeoutError::Disconnected) => Recv::Closed,
        }
    }

    /// Sends a control request and waits for its response. Other lines that arrive
    /// meanwhile are kept, in order, for the next `recv_timeout`.
    pub fn request(&mut self, line: &str, request_id: &str, timeout: Duration) -> AppResult<Value> {
        self.send(line)?;
        let deadline = Instant::now() + timeout;
        let mut held = Vec::new();
        let result = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(ParsedLine {
                    event:
                        Event::ControlResponse(ControlResponse {
                            request_id: id,
                            outcome,
                        }),
                    ..
                }) if id == request_id => {
                    break outcome.map_err(|e| {
                        AppError::Invalid(format!("the CLI refused the request: {e}"))
                    });
                }
                Ok(other) => held.push(other),
                Err(RecvTimeoutError::Timeout) => {
                    break Err(AppError::Invalid(format!(
                        "the CLI did not answer within {}s{}",
                        timeout.as_secs(),
                        self.stderr_suffix()
                    )));
                }
                Err(RecvTimeoutError::Disconnected) => {
                    break Err(AppError::Invalid(format!(
                        "the CLI exited before answering{}",
                        self.stderr_suffix()
                    )));
                }
            }
        };
        self.pending.extend(held);
        result
    }

    /// The startup handshake. The response lists commands, skills and models, and
    /// arrives within a few seconds, before any user message.
    pub fn initialize(&mut self, timeout: Duration) -> AppResult<Value> {
        let id = self.next_request_id();
        self.request(&protocol::initialize(&id), &id, timeout)
    }

    /// The last lines the process wrote to stderr.
    pub fn stderr_tail(&self) -> Vec<String> {
        let t = self.stderr_tail.lock().unwrap_or_else(|e| e.into_inner());
        t.iter().cloned().collect()
    }

    fn stderr_suffix(&self) -> String {
        let tail = self.stderr_tail();
        if tail.is_empty() {
            String::new()
        } else {
            format!(". Its last output was:\n{}", tail.join("\n"))
        }
    }

    /// Closes stdin, which ends the CLI after any running turn is cut off, and waits up
    /// to `grace` for it to exit before killing it.
    pub fn shutdown(&mut self, grace: Duration) {
        drop(self.writer.lock().unwrap_or_else(|e| e.into_inner()).take());
        let Some(child) = self.child.as_mut() else {
            return;
        };
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if let Ok(Some(_)) = child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Connection {
    /// Never leaves a CLI process running behind the app.
    fn drop(&mut self) {
        if let Some(child) = self.child.as_mut() {
            if let Ok(None) = child.try_wait() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

fn missing(stream: &str) -> AppError {
    AppError::Invalid(format!(
        "the CLI process has no {stream}; it must be spawned with piped stdio"
    ))
}

#[cfg(test)]
pub mod test_support {
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// A writer whose output the test can read back.
    #[derive(Clone, Default)]
    pub struct Captured(pub Arc<Mutex<Vec<u8>>>);

    impl Captured {
        pub fn lines(&self) -> Vec<String> {
            String::from_utf8(self.0.lock().unwrap().clone())
                .unwrap()
                .lines()
                .map(str::to_string)
                .collect()
        }
    }

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    pub fn fixture(name: &str) -> Vec<u8> {
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "fixtures", "cli", name]
            .iter()
            .collect();
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{Captured, fixture};
    use super::*;
    use std::io::Cursor;

    const WAIT: Duration = Duration::from_secs(5);

    fn replay(name: &str) -> (Connection, Captured) {
        let sent = Captured::default();
        let stdout = fixture(&format!("{name}.stdout.jsonl"));
        let conn = Connection::from_streams(Box::new(sent.clone()), Box::new(Cursor::new(stdout)));
        (conn, sent)
    }

    fn drain(conn: &mut Connection) -> Vec<Event> {
        let mut out = Vec::new();
        while let Recv::Line(l) = conn.recv_timeout(WAIT) {
            out.push(l.event);
        }
        out
    }

    /// The recorded handshake used request id `init-1`; this connection's first id is
    /// `as-1`, so the replay is rewritten to match.
    fn replay_with_id(name: &str, from: &str, to: &str) -> (Connection, Captured) {
        let sent = Captured::default();
        let stdout = String::from_utf8(fixture(&format!("{name}.stdout.jsonl")))
            .unwrap()
            .replace(
                &format!("\"request_id\":\"{from}\""),
                &format!("\"request_id\":\"{to}\""),
            );
        let conn = Connection::from_streams(
            Box::new(sent.clone()),
            Box::new(Cursor::new(stdout.into_bytes())),
        );
        (conn, sent)
    }

    #[test]
    fn replays_every_line_in_order_then_closes() {
        let (mut conn, _) = replay("permissions");
        let events = drain(&mut conn);
        let expected = String::from_utf8(fixture("permissions.stdout.jsonl")).unwrap();
        assert_eq!(
            events.len(),
            expected.lines().filter(|l| !l.is_empty()).count()
        );
        assert!(matches!(events.last(), Some(Event::Result(_))));
        assert!(matches!(conn.recv_timeout(WAIT), Recv::Closed));
    }

    #[test]
    fn initialize_returns_the_handshake_and_sends_one_line() {
        let (mut conn, sent) = replay_with_id("basic", "init-1", "as-1");
        let info = conn.initialize(WAIT).unwrap();
        assert!(info["commands"].is_array());
        let lines = sent.lines();
        assert_eq!(lines.len(), 1);
        let v: Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(v["request"]["subtype"], "initialize");
        assert_eq!(v["request_id"], "as-1");
    }

    /// Lines that arrive before the awaited response are not lost.
    #[test]
    fn lines_before_a_response_are_kept_in_order() {
        let before = r#"{"type":"system","subtype":"status","status":"requesting"}"#;
        let after = r#"{"type":"result","subtype":"success"}"#;
        let resp = r#"{"type":"control_response","response":{"subtype":"success","request_id":"as-1","response":{"ok":true}}}"#;
        let stdout = format!("{before}\n{resp}\n{after}\n");
        let mut conn = Connection::from_streams(
            Box::new(Captured::default()),
            Box::new(Cursor::new(stdout.into_bytes())),
        );
        let got = conn
            .request(&protocol::interrupt("as-1"), "as-1", WAIT)
            .unwrap();
        assert_eq!(got["ok"], true);
        let rest = drain(&mut conn);
        assert!(matches!(rest[0], Event::Status { .. }));
        assert!(matches!(rest[1], Event::Result(_)));
        assert_eq!(rest.len(), 2);
    }

    #[test]
    fn refused_and_unanswered_requests_are_errors() {
        let resp = r#"{"type":"control_response","response":{"subtype":"error","request_id":"as-1","error":"nope"}}"#;
        let mut conn = Connection::from_streams(
            Box::new(Captured::default()),
            Box::new(Cursor::new(format!("{resp}\n").into_bytes())),
        );
        let err = conn.initialize(WAIT).unwrap_err().to_string();
        assert!(err.contains("nope"), "{err}");

        // The stream ends without a response.
        let err = conn.initialize(WAIT).unwrap_err().to_string();
        assert!(err.contains("exited before answering"), "{err}");
    }

    #[test]
    fn send_fails_after_shutdown() {
        let (mut conn, sent) = replay("basic");
        conn.send(&protocol::user_message("s", "hi")).unwrap();
        conn.shutdown(Duration::ZERO);
        assert!(conn.send(&protocol::user_message("s", "again")).is_err());
        assert_eq!(sent.lines().len(), 1);
    }

    #[test]
    fn request_ids_are_unique() {
        let (mut conn, _) = replay("basic");
        let a = conn.next_request_id();
        let b = conn.next_request_id();
        assert_ne!(a, b);
    }

    /// Spawns the real CLI for one short turn. It costs a little money, so it only runs
    /// on request: `cargo test real_cli -- --ignored`.
    #[test]
    #[ignore]
    fn real_cli_handshake_and_turn() {
        use crate::launch;
        let repo = crate::git::test_support::temp_repo("main");
        let session_id = uuid::Uuid::new_v4().to_string();
        let spec = launch::LaunchSpec {
            claude_session_id: &session_id,
            permission_mode: "default",
            resume: false,
        };
        let program = launch::find_claude_from_env().unwrap();
        let mut cmd = launch::command(&program, &spec, repo.path()).unwrap();
        cmd.args(["--model", "haiku", "--max-budget-usd", "0.10"]);
        let mut conn = Connection::spawn(cmd).unwrap();

        let info = conn.initialize(Duration::from_secs(60)).unwrap();
        assert!(info["commands"].is_array());

        conn.send(&protocol::user_message(
            &session_id,
            "Reply with exactly the word: pineapple",
        ))
        .unwrap();
        let result = loop {
            match conn.recv_timeout(Duration::from_secs(120)) {
                Recv::Line(ParsedLine {
                    event: Event::Result(r),
                    ..
                }) => break r,
                Recv::Line(_) => continue,
                Recv::Timeout => panic!("no result; stderr: {:?}", conn.stderr_tail()),
                Recv::Closed => panic!("CLI exited; stderr: {:?}", conn.stderr_tail()),
            }
        };
        assert_eq!(result.subtype, "success");
        assert!(result.result.unwrap().to_lowercase().contains("pineapple"));

        conn.shutdown(Duration::from_secs(10));
        assert!(matches!(
            conn.recv_timeout(Duration::from_secs(10)),
            Recv::Closed
        ));
    }
}
