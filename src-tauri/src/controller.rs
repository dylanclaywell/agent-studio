//! The session controller: one thread per running session that owns its CLI
//! connection. Every write to the process happens on that thread, so a session has a
//! single writer by construction. It tracks turns, queues messages sent mid-turn,
//! holds permission requests until the user answers, and reports what happens through
//! an update callback (wired to Tauri events and the store elsewhere).

use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::Value;

use crate::error::{AppError, AppResult};
use crate::process::Connection;
use crate::protocol::{self, ControlResponse, Event, ParsedLine, PermissionRequest, TurnResult};

/// Session statuses (design doc §4) that the controller sets.
pub mod status {
    pub const PLANNING: &str = "PLANNING";
    pub const RUNNING: &str = "RUNNING";
    pub const AWAITING_USER: &str = "AWAITING_USER";
    pub const NEEDS_REVIEW: &str = "NEEDS_REVIEW";
    pub const IDLE: &str = "IDLE";
    pub const ERROR: &str = "ERROR";
}

/// How long `Stop` waits for the CLI to exit before killing it.
const STOP_GRACE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub enum Command {
    /// A user message. Sent now if the agent is idle, otherwise after the current turn.
    Send(String),
    /// Ends the current turn. Queued messages are still sent afterwards.
    Interrupt,
    /// Changes the working mode of the running session (the CLI's mode name).
    SetMode(String),
    /// Answers a pending permission request.
    Answer {
        request_id: String,
        decision: Decision,
    },
    /// Ends the process.
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    AllowOnce,
    /// Applies the CLI's suggestions, rewritten to last only for this session.
    AllowForSession,
    /// The message is what the agent sees as the tool's error.
    Deny(String),
    /// Answers an `AskUserQuestion` request: question text -> chosen label(s).
    Answer(std::collections::BTreeMap<String, String>),
}

#[derive(Debug, Clone)]
pub enum Update {
    Status(&'static str),
    /// The CLI reported a new permission mode.
    Mode(String),
    /// Chat content and anything else for the session's event log.
    Cli(Event),
    PermissionPending(PermissionRequest),
    PermissionResolved {
        request_id: String,
    },
    /// A message was sent to the CLI and its turn has begun. Messages sent while a turn
    /// runs are queued, so this is when that message's turn starts, not when it was sent.
    TurnStarted {
        text: String,
    },
    TurnEnded {
        result: TurnResult,
        /// This turn's cost (the CLI reports a running total).
        cost_usd: f64,
    },
    /// Something went wrong that the user may need to know about; the session goes on.
    Problem(String),
    /// A turn ended in an error the user should see (an attention item). Reported for
    /// terminal sessions, by their hooks.
    TurnFailed(String),
    /// The process ended. `error` is set when it wasn't asked to stop.
    Exited {
        error: Option<String>,
    },
}

pub struct SessionConfig {
    pub claude_session_id: String,
    /// The mode restored after a plan is approved.
    pub working_mode: String,
    /// The mode the process was started in: the working mode, or `plan`.
    pub start_mode: String,
}

enum Input {
    Line(ParsedLine),
    Closed,
    Cmd(Command),
}

/// The app's handle to a running session.
pub struct SessionHandle {
    tx: Sender<Input>,
    thread: Option<JoinHandle<()>>,
}

impl SessionHandle {
    /// Takes over a connection whose handshake is done and starts its thread.
    /// `has_changes` reports whether the worktree differs from its base; it decides
    /// between `NEEDS_REVIEW` and `IDLE` when a turn ends.
    pub fn start(
        mut conn: Connection,
        config: SessionConfig,
        on_update: impl FnMut(Update) + Send + 'static,
        has_changes: impl Fn() -> bool + Send + 'static,
    ) -> SessionHandle {
        let (tx, rx) = mpsc::channel();
        let (held, lines) = conn.take_incoming();
        let forward = tx.clone();
        std::thread::spawn(move || {
            for line in held.into_iter().chain(lines.iter()) {
                if forward.send(Input::Line(line)).is_err() {
                    return;
                }
            }
            let _ = forward.send(Input::Closed);
        });

        let mut actor = Actor {
            conn,
            current_mode: config.start_mode.clone(),
            config,
            on_update: Box::new(on_update),
            has_changes: Box::new(has_changes),
            turn_running: false,
            queue: VecDeque::new(),
            pending: Vec::new(),
            awaiting: HashMap::new(),
            cost_total: 0.0,
            status: None,
            stopping: false,
        };
        let thread = std::thread::spawn(move || {
            actor.refresh_status();
            for input in rx {
                if !actor.handle(input) {
                    break;
                }
            }
        });
        SessionHandle {
            tx,
            thread: Some(thread),
        }
    }

    pub fn command(&self, cmd: Command) -> AppResult<()> {
        self.tx
            .send(Input::Cmd(cmd))
            .map_err(|_| AppError::Invalid("the session's process has ended".into()))
    }

    /// Waits for the session thread to finish (after `Stop` or the process exiting).
    pub fn join(mut self) {
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct Actor {
    conn: Connection,
    config: SessionConfig,
    on_update: Box<dyn FnMut(Update) + Send>,
    has_changes: Box<dyn Fn() -> bool + Send>,
    current_mode: String,
    turn_running: bool,
    queue: VecDeque<String>,
    pending: Vec<PermissionRequest>,
    /// Control requests the app sent and is waiting on, by id, with what they were.
    awaiting: HashMap<String, &'static str>,
    cost_total: f64,
    status: Option<&'static str>,
    stopping: bool,
}

impl Actor {
    /// Returns false when the session is over.
    fn handle(&mut self, input: Input) -> bool {
        match input {
            Input::Cmd(cmd) => self.command(cmd),
            Input::Line(line) => self.line(line),
            Input::Closed => {
                self.closed();
                return false;
            }
        }
        true
    }

    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::Send(text) if self.turn_running => self.queue.push_back(text),
            Command::Send(text) => self.start_turn(&text),
            Command::Interrupt => {
                if self.turn_running {
                    self.control("interrupt", protocol::interrupt);
                }
            }
            Command::SetMode(mode) => {
                self.config.working_mode = mode.clone();
                self.control("set_permission_mode", |id| {
                    protocol::set_permission_mode(id, &mode)
                });
            }
            Command::Answer {
                request_id,
                decision,
            } => self.answer(&request_id, decision),
            Command::Stop => {
                self.stopping = true;
                self.conn.shutdown(STOP_GRACE);
            }
        }
    }

    fn start_turn(&mut self, text: &str) {
        let line = protocol::user_message(&self.config.claude_session_id, text);
        match self.conn.send(&line) {
            Ok(()) => {
                self.turn_running = true;
                self.emit(Update::TurnStarted { text: text.to_string() });
            }
            Err(e) => self.problem(format!("could not send the message: {e}")),
        }
        self.refresh_status();
    }

    /// Sends a control request built from a fresh id and remembers it.
    fn control(&mut self, what: &'static str, build: impl FnOnce(&str) -> String) {
        let id = self.conn.next_request_id();
        match self.conn.send(&build(&id)) {
            Ok(()) => {
                self.awaiting.insert(id, what);
            }
            Err(e) => self.problem(format!("could not send {what}: {e}")),
        }
    }

    fn answer(&mut self, request_id: &str, decision: Decision) {
        let Some(pos) = self.pending.iter().position(|r| r.request_id == request_id) else {
            self.problem(format!("no pending permission request {request_id}"));
            return;
        };
        let req = self.pending.remove(pos);
        let allowed = !matches!(decision, Decision::Deny(_));
        let line = match &decision {
            Decision::AllowOnce => protocol::allow(&req, &[]),
            Decision::AllowForSession => protocol::allow(&req, &session_permissions(&req)),
            Decision::Deny(message) => protocol::deny(&req, message),
            Decision::Answer(answers) => protocol::allow_with_answers(&req, answers),
        };
        if let Err(e) = self.conn.send(&line) {
            self.problem(format!("could not answer the permission request: {e}"));
        }
        self.emit(Update::PermissionResolved {
            request_id: req.request_id.clone(),
        });
        // Approving a plan switches the CLI to manual mode; restore the working mode.
        if allowed && req.tool_name == "ExitPlanMode" {
            let mode = self.config.working_mode.clone();
            self.current_mode = mode.clone();
            self.control("set_permission_mode", |id| {
                protocol::set_permission_mode(id, &mode)
            });
        }
        self.refresh_status();
    }

    fn line(&mut self, line: ParsedLine) {
        if let Event::Unknown { .. } | Event::Malformed { .. } = &line.event {
            // Skipped, but kept in the log: it may be a new CLI event worth handling.
            let raw: String = line.raw.chars().take(500).collect();
            eprintln!("[cli] unhandled line ({:?}): {raw}", line.event);
        }
        let event = line.event;
        match event {
            Event::PermissionRequest(req) => {
                self.pending.push(req.clone());
                self.emit(Update::PermissionPending(req));
                self.refresh_status();
            }
            Event::OtherControlRequest {
                request_id,
                subtype,
            } => {
                let msg = format!("Agent Studio does not support the \"{subtype}\" request");
                if let Err(e) = self.conn.send(&protocol::error_response(&request_id, &msg)) {
                    self.problem(format!("could not refuse {subtype}: {e}"));
                }
                self.problem(format!("refused an unsupported CLI request: {subtype}"));
            }
            Event::ControlResponse(ControlResponse {
                request_id,
                outcome,
            }) => {
                if let (Some(what), Err(e)) = (self.awaiting.remove(&request_id), outcome) {
                    self.problem(format!("the CLI refused {what}: {e}"));
                }
            }
            Event::Status {
                permission_mode: Some(mode),
                ..
            } => {
                self.current_mode = mode.clone();
                self.emit(Update::Mode(mode));
                self.refresh_status();
            }
            Event::Result(result) => self.turn_ended(result),
            other => self.emit(Update::Cli(other)),
        }
    }

    fn turn_ended(&mut self, result: TurnResult) {
        self.turn_running = false;
        let total = result.total_cost_usd.unwrap_or(self.cost_total);
        let cost_usd = cost_delta(self.cost_total, total);
        self.cost_total = total;
        // A finished turn can't still be waiting on the user.
        for req in std::mem::take(&mut self.pending) {
            self.emit(Update::PermissionResolved {
                request_id: req.request_id,
            });
        }
        self.emit(Update::TurnEnded { result, cost_usd });
        match self.queue.pop_front() {
            Some(next) => self.start_turn(&next),
            None => self.refresh_status(),
        }
    }

    fn closed(&mut self) {
        self.turn_running = false;
        for req in std::mem::take(&mut self.pending) {
            self.emit(Update::PermissionResolved {
                request_id: req.request_id,
            });
        }
        if self.stopping {
            self.emit(Update::Exited { error: None });
            self.set_status(status::IDLE);
        } else {
            let tail = self.conn.stderr_tail();
            let error = if tail.is_empty() {
                "the CLI exited unexpectedly".to_string()
            } else {
                format!("the CLI exited unexpectedly:\n{}", tail.join("\n"))
            };
            self.emit(Update::Exited { error: Some(error) });
            self.set_status(status::ERROR);
        }
    }

    fn refresh_status(&mut self) {
        let facts = Facts {
            pending_permission: !self.pending.is_empty(),
            turn_running: self.turn_running,
            planning: self.current_mode == "plan",
        };
        let s = derive_status(&facts, &*self.has_changes);
        self.set_status(s);
    }

    fn set_status(&mut self, s: &'static str) {
        if self.status != Some(s) {
            self.status = Some(s);
            self.emit(Update::Status(s));
        }
    }

    fn problem(&mut self, msg: String) {
        self.emit(Update::Problem(msg));
    }

    fn emit(&mut self, update: Update) {
        (self.on_update)(update);
    }
}

struct Facts {
    pending_permission: bool,
    turn_running: bool,
    planning: bool,
}

/// The status of a live session. `has_changes` is only consulted when the agent is at
/// rest outside plan mode.
fn derive_status(f: &Facts, has_changes: &dyn Fn() -> bool) -> &'static str {
    if f.pending_permission {
        status::AWAITING_USER
    } else if f.planning {
        status::PLANNING
    } else if f.turn_running {
        status::RUNNING
    } else if has_changes() {
        status::NEEDS_REVIEW
    } else {
        status::IDLE
    }
}

/// The cost of the latest turn, from the CLI's running totals. A total lower than the
/// previous one means the process restarted and the count began again.
fn cost_delta(previous_total: f64, total: f64) -> f64 {
    if total >= previous_total {
        total - previous_total
    } else {
        total
    }
}

/// The request's suggestions, limited to this session. The CLI suggests some rules
/// with a persistent destination (e.g. `localSettings`, which writes to the worktree's
/// `.claude/settings.local.json`); "allow for this session" must not do that.
fn session_permissions(req: &PermissionRequest) -> Vec<Value> {
    req.permission_suggestions
        .iter()
        .cloned()
        .map(|mut s| {
            if s.get("destination").is_some() {
                s["destination"] = "session".into();
            }
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::test_support::FakeCli;
    use crate::protocol::StreamEvent;
    use std::sync::mpsc::Receiver;

    const WAIT: Duration = Duration::from_secs(5);

    struct Harness {
        fake: FakeCli,
        handle: SessionHandle,
        updates: Receiver<Update>,
        session_id: String,
    }

    fn start(fixture: &str, working_mode: &str, start_mode: &str, has_changes: bool) -> Harness {
        let (fake, mut conn) = FakeCli::replay(fixture);
        conn.initialize(WAIT).unwrap();
        let session_id = "00000000-0000-0000-0000-00000000abcd".to_string();
        let (tx, updates) = mpsc::channel();
        let handle = SessionHandle::start(
            conn,
            SessionConfig {
                claude_session_id: session_id.clone(),
                working_mode: working_mode.into(),
                start_mode: start_mode.into(),
            },
            move |u| {
                let _ = tx.send(u);
            },
            move || has_changes,
        );
        Harness {
            fake,
            handle,
            updates,
            session_id,
        }
    }

    impl Harness {
        /// Collects updates until one matches, panicking after a timeout.
        fn until(&self, what: &str, pred: impl Fn(&Update) -> bool) -> Vec<Update> {
            let mut seen = Vec::new();
            loop {
                match self.updates.recv_timeout(WAIT) {
                    Ok(u) => {
                        let done = pred(&u);
                        seen.push(u);
                        if done {
                            return seen;
                        }
                    }
                    Err(_) => panic!("timed out waiting for {what}; saw {seen:#?}"),
                }
            }
        }

        fn turn_ended(&self) -> (TurnResult, f64, Vec<Update>) {
            let seen = self.until("turn end", |u| matches!(u, Update::TurnEnded { .. }));
            let Some(Update::TurnEnded { result, cost_usd }) = seen.last().cloned() else {
                unreachable!()
            };
            (result, cost_usd, seen)
        }

        fn permission(&self) -> PermissionRequest {
            let seen = self.until("permission request", |u| {
                matches!(u, Update::PermissionPending(_))
            });
            let Some(Update::PermissionPending(req)) = seen.last().cloned() else {
                unreachable!()
            };
            req
        }

        fn send(&self, cmd: Command) {
            self.handle.command(cmd).unwrap();
        }

        fn sent_of_type(&self, ty: &str) -> Vec<Value> {
            self.fake
                .sent_json()
                .into_iter()
                .filter(|v| v["type"] == ty)
                .collect()
        }
    }

    fn statuses(updates: &[Update]) -> Vec<&'static str> {
        updates
            .iter()
            .filter_map(|u| match u {
                Update::Status(s) => Some(*s),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn basic_turn_runs_then_rests() {
        let h = start("basic", "default", "default", false);
        h.send(Command::Send(
            "Reply with exactly the word: pineapple".into(),
        ));
        let (result, cost, seen) = h.turn_ended();
        assert_eq!(result.result.as_deref(), Some("pineapple"));
        assert!(cost > 0.0);
        // The turn's start names the message it began with.
        assert!(seen.iter().any(|u| matches!(
            u,
            Update::TurnStarted { text } if text == "Reply with exactly the word: pineapple"
        )));
        assert!(seen.iter().any(|u| matches!(
            u,
            Update::Cli(Event::Stream {
                event: StreamEvent::TextDelta { .. },
                ..
            })
        )));
        let after = h.until("idle", |u| matches!(u, Update::Status(status::IDLE)));
        assert_eq!(
            statuses(&[seen, after].concat()),
            [status::IDLE, status::RUNNING, status::IDLE]
        );

        let msgs = h.sent_of_type("user");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["session_id"], h.session_id.as_str());
    }

    #[test]
    fn a_question_is_answered_with_the_chosen_labels() {
        let h = start("question", "default", "default", false);
        h.send(Command::Send("ask me a color".into()));
        let q = h.permission();
        assert_eq!(q.tool_name, "AskUserQuestion");
        let text = q.input["questions"][0]["question"].as_str().unwrap().to_string();
        h.send(Command::Answer {
            request_id: q.request_id.clone(),
            decision: Decision::Answer([(text.clone(), "Blue".into())].into()),
        });
        let (result, _, _) = h.turn_ended();
        assert_eq!(result.result.as_deref(), Some("You chose Blue."));
        let sent = h.sent_of_type("control_response");
        let body = &sent.last().unwrap()["response"]["response"];
        assert_eq!(body["behavior"], "allow");
        assert_eq!(body["updatedInput"]["answers"][&text], "Blue");
        assert_eq!(body["updatedInput"]["questions"], q.input["questions"]);
    }

    /// Covers queuing, allow-for-session, deny, and cost totals across turns.
    #[test]
    fn permissions_queue_and_cost() {
        let h = start("permissions", "default", "default", true);
        h.send(Command::Send("create a.txt".into()));
        h.send(Command::Send("create b.txt".into()));

        let write = h.permission();
        assert_eq!(write.tool_name, "Write");
        h.until("awaiting user", |u| {
            matches!(u, Update::Status(status::AWAITING_USER))
        });
        // The second message waits for the first turn to end.
        assert_eq!(h.sent_of_type("user").len(), 1);
        h.send(Command::Answer {
            request_id: write.request_id.clone(),
            decision: Decision::AllowForSession,
        });

        let (_, cost1, seen) = h.turn_ended();
        assert!(
            seen.iter()
                .any(|u| matches!(u, Update::Mode(m) if m == "acceptEdits"))
        );
        assert!(seen.iter().any(|u| matches!(
            u, Update::PermissionResolved { request_id } if *request_id == write.request_id
        )));
        let (_, cost2, _) = h.turn_ended();
        assert_eq!(h.sent_of_type("user").len(), 2);

        h.send(Command::Send("git add a.txt".into()));
        let bash = h.permission();
        assert_eq!(bash.tool_name, "Bash");
        h.send(Command::Answer {
            request_id: bash.request_id.clone(),
            decision: Decision::Deny("Not now. Tell me you were denied and stop.".into()),
        });
        let (result, cost3, _) = h.turn_ended();
        assert_eq!(result.permission_denials[0].tool_name, "Bash");
        h.until("needs review", |u| {
            matches!(u, Update::Status(status::NEEDS_REVIEW))
        });

        // The allow-for-session answer carried the suggestions as session rules.
        let answers = h.sent_of_type("control_response");
        let allow = &answers[0]["response"]["response"];
        assert_eq!(allow["behavior"], "allow");
        assert_eq!(allow["updatedPermissions"][0]["mode"], "acceptEdits");
        assert_eq!(allow["updatedPermissions"][0]["destination"], "session");
        assert_eq!(answers[1]["response"]["response"]["behavior"], "deny");

        // Per-turn costs add up to the CLI's final running total.
        assert!(cost1 > 0.0 && cost2 > 0.0 && cost3 > 0.0);
        let total = result.total_cost_usd.unwrap();
        assert!((cost1 + cost2 + cost3 - total).abs() < 1e-9);
    }

    #[test]
    fn interrupt_ends_the_turn_and_the_session_continues() {
        let h = start("interrupt", "default", "default", false);
        h.send(Command::Send("Write a story".into()));
        h.until("streamed text", |u| {
            matches!(
                u,
                Update::Cli(Event::Stream {
                    event: StreamEvent::TextDelta { .. },
                    ..
                })
            )
        });
        h.send(Command::Interrupt);
        let (first, _, _) = h.turn_ended();
        assert_eq!(first.subtype, "error_during_execution");

        h.send(Command::Send(
            "Reply with exactly the word: still-here".into(),
        ));
        let (second, _, _) = h.turn_ended();
        assert_eq!(second.result.as_deref(), Some("still-here"));
        assert_eq!(
            h.sent_of_type("control_request")[1]["request"]["subtype"],
            "interrupt"
        );
    }

    #[test]
    fn interrupt_when_idle_sends_nothing() {
        let h = start("basic", "default", "default", false);
        h.send(Command::Interrupt);
        h.send(Command::Stop);
        h.until("exit", |u| matches!(u, Update::Exited { .. }));
        assert_eq!(h.sent_of_type("control_request").len(), 1); // the handshake
    }

    #[test]
    fn approving_a_plan_restores_the_working_mode() {
        let h = start("plan", "auto", "plan", true);
        h.send(Command::Send("plan notes.txt".into()));
        h.until("planning", |u| {
            matches!(u, Update::Status(status::PLANNING))
        });
        let plan = h.permission();
        assert_eq!(plan.tool_name, "ExitPlanMode");
        h.until("awaiting user", |u| {
            matches!(u, Update::Status(status::AWAITING_USER))
        });
        h.send(Command::Answer {
            request_id: plan.request_id.clone(),
            decision: Decision::AllowOnce,
        });
        let (result, _, _) = h.turn_ended();
        assert_eq!(result.subtype, "success");
        h.until("needs review", |u| {
            matches!(u, Update::Status(status::NEEDS_REVIEW))
        });

        let set_mode: Vec<Value> = h
            .sent_of_type("control_request")
            .into_iter()
            .filter(|v| v["request"]["subtype"] == "set_permission_mode")
            .collect();
        assert_eq!(set_mode.len(), 1);
        assert_eq!(set_mode[0]["request"]["mode"], "auto");
    }

    #[test]
    fn unsupported_control_requests_are_refused() {
        let line =
            r#"{"type":"control_request","request_id":"cli-7","request":{"subtype":"mystery"}}"#;
        let sent = crate::process::test_support::Captured::default();
        let conn = Connection::from_streams(
            Box::new(sent.clone()),
            Box::new(std::io::Cursor::new(format!("{line}\n").into_bytes())),
        );
        let (tx, updates) = mpsc::channel();
        let handle = SessionHandle::start(
            conn,
            SessionConfig {
                claude_session_id: "s".into(),
                working_mode: "default".into(),
                start_mode: "default".into(),
            },
            move |u| {
                let _ = tx.send(u);
            },
            || false,
        );
        handle.join();
        let all: Vec<Update> = updates.try_iter().collect();
        assert!(
            all.iter()
                .any(|u| matches!(u, Update::Problem(m) if m.contains("mystery")))
        );
        let reply: Value = serde_json::from_str(&sent.lines()[0]).unwrap();
        assert_eq!(reply["response"]["subtype"], "error");
        assert_eq!(reply["response"]["request_id"], "cli-7");
    }

    #[test]
    fn unexpected_exit_is_an_error() {
        let h = start("basic", "default", "default", false);
        h.send(Command::Send("hi".into()));
        h.turn_ended();
        h.fake.crash();
        let seen = h.until("error", |u| matches!(u, Update::Status(status::ERROR)));
        assert!(
            seen.iter()
                .any(|u| matches!(u, Update::Exited { error: Some(_) }))
        );
    }

    #[test]
    fn stop_ends_the_session_cleanly() {
        let h = start("basic", "default", "default", false);
        h.send(Command::Stop);
        let seen = h.until("exit", |u| matches!(u, Update::Exited { .. }));
        assert!(matches!(seen.last(), Some(Update::Exited { error: None })));
        let Harness { handle, .. } = h;
        let tx = handle.tx.clone();
        handle.join();
        assert!(tx.send(Input::Cmd(Command::Interrupt)).is_err());
    }

    #[test]
    fn answering_an_unknown_request_is_a_problem() {
        let h = start("basic", "default", "default", false);
        h.send(Command::Answer {
            request_id: "nope".into(),
            decision: Decision::AllowOnce,
        });
        h.until(
            "problem",
            |u| matches!(u, Update::Problem(m) if m.contains("nope")),
        );
    }

    #[test]
    fn status_rules() {
        let s = |pending, running, planning, changes: bool| {
            derive_status(
                &Facts {
                    pending_permission: pending,
                    turn_running: running,
                    planning,
                },
                &move || changes,
            )
        };
        assert_eq!(s(true, true, true, true), status::AWAITING_USER);
        assert_eq!(s(false, true, true, false), status::PLANNING);
        assert_eq!(s(false, false, true, true), status::PLANNING);
        assert_eq!(s(false, true, false, true), status::RUNNING);
        assert_eq!(s(false, false, false, true), status::NEEDS_REVIEW);
        assert_eq!(s(false, false, false, false), status::IDLE);
    }

    #[test]
    fn cost_is_the_difference_and_survives_a_restart() {
        assert!((cost_delta(0.0025, 0.0033) - 0.0008).abs() < 1e-12);
        assert_eq!(cost_delta(0.0, 0.002), 0.002);
        // A resumed process reports a fresh, lower total.
        assert_eq!(cost_delta(0.05, 0.003), 0.003);
    }

    #[test]
    fn session_permissions_never_persist() {
        let req = PermissionRequest {
            request_id: "r".into(),
            tool_name: "Bash".into(),
            display_name: None,
            input: Value::Null,
            description: None,
            permission_suggestions: vec![
                serde_json::json!({"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"git add *"}],"behavior":"allow","destination":"localSettings"}),
                serde_json::json!({"type":"setMode","mode":"acceptEdits","destination":"session"}),
            ],
            tool_use_id: None,
        };
        let out = session_permissions(&req);
        assert!(out.iter().all(|s| s["destination"] == "session"));
        assert_eq!(out[0]["rules"][0]["ruleContent"], "git add *");
    }
}
