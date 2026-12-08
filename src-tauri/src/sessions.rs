//! The session manager: starts a session's CLI process when it's needed, keeps the
//! running controllers, saves what they report to the store, and passes it on to the
//! frontend as events. Independent of Tauri; `lib.rs` supplies the event emitter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use serde_json::{Value, json};

use crate::controller::{self, Command, Decision, SessionConfig, SessionHandle, Update};
use crate::error::{AppError, AppResult};
use crate::process::Connection;
use crate::protocol::Event;
use crate::store::Store;
use crate::{attention, git, history, launch, modes, reviews};

/// How long the CLI gets to answer the startup handshake.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);

/// What a launcher is asked to start.
#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub worktree: PathBuf,
    pub claude_session_id: String,
    /// A working mode or `plan`.
    pub permission_mode: String,
    pub resume: bool,
}

pub type Launcher = Box<dyn Fn(&Launch) -> AppResult<Connection> + Send + Sync>;

/// An event for the frontend: a name (e.g. `session-status`) and a JSON payload.
#[derive(Debug, Clone)]
pub struct AppEvent {
    pub name: &'static str,
    pub payload: Value,
}

pub type Emitter = Arc<dyn Fn(AppEvent) + Send + Sync>;

pub struct SessionManager {
    store: Arc<Mutex<Store>>,
    running: Arc<Mutex<HashMap<String, Running>>>,
    /// Held while a process starts, so two messages can't start two processes for one
    /// session. Starts are rare and take a few seconds; commands to running sessions
    /// don't wait on this.
    starting: Mutex<()>,
    next_generation: std::sync::atomic::AtomicU64,
    launcher: Launcher,
    emit: Emitter,
}

/// A running session. `generation` tells a replacement process from the one before
/// it, so a late exit from the old process can't remove the new one.
struct Running {
    generation: u64,
    handle: SessionHandle,
}

/// Starts the real CLI, found fresh on each launch so a newly installed CLI is used.
pub fn cli_launcher() -> Launcher {
    Box::new(|l: &Launch| {
        let program = launch::find_claude_from_env()?;
        let spec = launch::LaunchSpec {
            claude_session_id: &l.claude_session_id,
            permission_mode: &l.permission_mode,
            resume: l.resume,
        };
        Connection::spawn(launch::command(&program, &spec, &l.worktree)?)
    })
}

impl SessionManager {
    pub fn new(store: Arc<Mutex<Store>>, launcher: Launcher, emit: Emitter) -> SessionManager {
        SessionManager {
            store,
            running: Arc::new(Mutex::new(HashMap::new())),
            starting: Mutex::new(()),
            next_generation: std::sync::atomic::AtomicU64::new(0),
            launcher,
            emit,
        }
    }

    /// Sends a message, starting the session's process first if it isn't running.
    /// `plan` starts a new process in plan mode; it has no effect on a running one.
    pub fn send_message(&self, session_id: &str, text: &str, plan: bool) -> AppResult<()> {
        // Saved before sending, so it comes before the agent's reply in the history.
        record_history(&self.store, session_id, history::USER_MESSAGE, &json!({ "text": text }));
        if self.try_send(session_id, text)? {
            return Ok(());
        }
        let _starting = lock(&self.starting)?;
        // Another message may have started it while this one waited.
        if self.try_send(session_id, text)? {
            return Ok(());
        }
        let generation = self
            .next_generation
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let handle = self.start(session_id, plan, generation)?;
        handle.command(Command::Send(text.into()))?;
        lock(&self.running)?.insert(session_id.to_string(), Running { generation, handle });
        Ok(())
    }

    /// Sends to a running process. False if there is none, or it has just ended.
    fn try_send(&self, session_id: &str, text: &str) -> AppResult<bool> {
        let mut running = lock(&self.running)?;
        if let Some(r) = running.get(session_id) {
            if r.handle.command(Command::Send(text.into())).is_ok() {
                return Ok(true);
            }
            running.remove(session_id);
        }
        Ok(false)
    }

    pub fn interrupt(&self, session_id: &str) -> AppResult<()> {
        self.command(session_id, Command::Interrupt)
    }

    /// Answers the permission request or question behind an open attention item.
    pub fn respond_permission(&self, item_id: &str, decision: Decision) -> AppResult<()> {
        let item = lock(&self.store)?.get_attention(item_id)?;
        if item.resolved_at.is_some() {
            return Err(AppError::Invalid("this request has already been answered".into()));
        }
        let Some(request_id) = item.request_id else {
            return Err(AppError::Invalid("this item isn't a request to answer".into()));
        };
        // Either can be denied; a question is otherwise answered, a permission allowed.
        let is_question = item.kind == attention::kind::QUESTION;
        let fits = match decision {
            Decision::Deny(_) => true,
            Decision::Answer(_) => is_question,
            Decision::AllowOnce | Decision::AllowForSession => !is_question,
        };
        if !fits {
            return Err(AppError::Invalid(
                "a question takes answers, and a permission takes allow or deny".into(),
            ));
        }
        self.command(
            &item.session_id,
            Command::Answer {
                request_id,
                decision,
            },
        )
    }

    /// Changes the session's working mode, and the running process's mode if any.
    pub fn set_working_mode(&self, session_id: &str, mode: &str) -> AppResult<()> {
        let mode = modes::validate(mode)?;
        lock(&self.store)?.set_working_mode(session_id, &mode)?;
        let running = lock(&self.running)?;
        if let Some(r) = running.get(session_id) {
            r.handle.command(Command::SetMode(mode))?;
        }
        Ok(())
    }

    /// Stops the session's process and waits for it to exit. Does nothing if it isn't
    /// running.
    pub fn stop(&self, session_id: &str) -> AppResult<()> {
        let removed = lock(&self.running)?.remove(session_id);
        if let Some(Running { handle, .. }) = removed {
            let _ = handle.command(Command::Stop);
            handle.join();
        }
        Ok(())
    }

    /// Stops every running process; used when the app exits.
    pub fn stop_all(&self) {
        let handles: Vec<SessionHandle> = match self.running.lock() {
            Ok(mut r) => r.drain().map(|(_, r)| r.handle).collect(),
            Err(_) => return,
        };
        for h in &handles {
            let _ = h.command(Command::Stop);
        }
        for h in handles {
            h.join();
        }
    }

    /// Saves and reports updates for a session running in a terminal (from its hooks), as
    /// for a headless process's. It never sends `Exited`, so no process is forgotten.
    pub fn terminal_updates(&self, session_id: &str) -> impl FnMut(Update) + Send + 'static {
        self.update_handler(session_id, true, u64::MAX)
    }

    #[cfg(test)]
    pub fn is_running(&self, session_id: &str) -> bool {
        lock(&self.running)
            .map(|r| r.contains_key(session_id))
            .unwrap_or(false)
    }

    fn command(&self, session_id: &str, cmd: Command) -> AppResult<()> {
        let running = lock(&self.running)?;
        let r = running
            .get(session_id)
            .ok_or_else(|| AppError::Invalid("the session isn't running".into()))?;
        r.handle.command(cmd)
    }

    /// Launches the process, runs the handshake and starts its controller.
    fn start(&self, session_id: &str, plan: bool, generation: u64) -> AppResult<SessionHandle> {
        let session = lock(&self.store)?.get_session(session_id)?;
        let start_mode = if plan {
            "plan".to_string()
        } else {
            session.working_mode.clone()
        };
        let launched = (self.launcher)(&Launch {
            worktree: PathBuf::from(&session.worktree_path),
            claude_session_id: session.claude_session_id.clone(),
            permission_mode: start_mode.clone(),
            resume: session.conversation_started,
        })
        .and_then(|mut conn| conn.initialize(HANDSHAKE_TIMEOUT).map(|info| (conn, info)));
        let (conn, mut info) = match launched {
            Ok(ok) => ok,
            Err(e) => {
                let msg = format!("could not start the agent: {e}");
                let items = {
                    let store = lock(&self.store)?;
                    store.set_session_state(session_id, controller::status::ERROR, None)?;
                    attention::error(&store, session_id, &format!("Could not start the agent: {e}"))?
                };
                self.send_event("session-status", session_id, json!({ "status": "ERROR" }));
                self.send_event("session-problem", session_id, json!({ "message": msg }));
                for item in items {
                    self.send_event("attention-changed", session_id, json!({ "item": item }));
                }
                return Err(AppError::Invalid(msg));
            }
        };
        // The handshake response names the signed-in account; the UI doesn't need it.
        if let Some(obj) = info.as_object_mut() {
            obj.remove("account");
        }
        self.send_event("session-info", session_id, json!({ "info": info }));

        let worktree = session.worktree_path.clone();
        let base = session.base_branch.clone();
        Ok(SessionHandle::start(
            conn,
            SessionConfig {
                claude_session_id: session.claude_session_id,
                working_mode: session.working_mode,
                start_mode,
            },
            self.update_handler(session_id, session.conversation_started, generation),
            move || git::has_changes(Path::new(&worktree), &base).unwrap_or(false),
        ))
    }

    /// Saves each controller update to the store and passes it on to the frontend.
    fn update_handler(
        &self,
        session_id: &str,
        conversation_started: bool,
        generation: u64,
    ) -> impl FnMut(Update) + Send + 'static {
        let id = session_id.to_string();
        let store = self.store.clone();
        let running = self.running.clone();
        let emit = self.emit.clone();
        let mut status: &'static str = controller::status::IDLE;
        let mut started = conversation_started;
        move |update| {
            let send = |name, mut payload: Value| {
                record_history(&store, &id, name, &payload);
                payload["sessionId"] = id.clone().into();
                emit(AppEvent { name, payload });
            };
            // Each update is saved before it is sent, so a listener that reloads from
            // the store on an event sees what the event says.
            let attention = with_store(&store, |st| attention::apply(st, &id, &update));
            let saved = match update {
                Update::Status(s) => {
                    status = s;
                    let r = with_store(&store, |st| st.set_session_state(&id, s, None));
                    send("session-status", json!({ "status": s }));
                    r
                }
                Update::Mode(mode) => {
                    let r = with_store(&store, |st| st.set_session_state(&id, status, Some(&mode)));
                    send("session-mode", json!({ "mode": mode }));
                    r
                }
                Update::Cli(event) => {
                    // `system/init` means the CLI has created the conversation.
                    let r = if !started && matches!(event, Event::SystemInit(_)) {
                        started = true;
                        with_store(&store, |st| st.mark_conversation_started(&id))
                    } else {
                        Ok(())
                    };
                    send("session-stream", json!({ "event": event }));
                    r
                }
                // Reported as attention items (below).
                Update::PermissionPending(_) | Update::PermissionResolved { .. } => Ok(()),
                // Review comments carried by this turn's message are what it should answer.
                Update::TurnStarted { text } => with_store(&store, |st| reviews::turn_started(st, &id, &text)),
                Update::TurnEnded { result, cost_usd } => {
                    let r = with_store(&store, |st| st.add_session_cost(&id, cost_usd));
                    // Replies to review comments, saved before the turn is announced so
                    // the review view reloads them on it.
                    let replied =
                        with_store(&store, |st| reviews::turn_ended(st, &id, result.result.as_deref()));
                    let r = r.and(replied);
                    send(
                        "session-turn",
                        json!({ "result": result, "costUsd": cost_usd }),
                    );
                    r
                }
                // Reported as an attention item (below).
                Update::TurnFailed(_) => Ok(()),
                Update::Problem(message) => {
                    eprintln!("[session {id}] {message}");
                    send("session-problem", json!({ "message": message }));
                    Ok(())
                }
                Update::Exited { error } => {
                    if let Ok(mut r) = running.lock() {
                        if r.get(&id).is_some_and(|r| r.generation == generation) {
                            r.remove(&id);
                        }
                    }
                    send("session-exited", json!({ "error": error }));
                    // A turn cut short can't answer the review comments it was asked about.
                    with_store(&store, |st| st.finish_turn(&id).map(|_| ()))
                }
            };
            let attention = attention.map(|items| {
                for item in items {
                    send("attention-changed", json!({ "item": item }));
                }
            });
            if let Err(e) = saved.and(attention) {
                eprintln!("[session {id}] could not save session state: {e}");
                send(
                    "session-problem",
                    json!({ "message": format!("could not save session state: {e}") }),
                );
            }
        }
    }

    fn send_event(&self, name: &'static str, session_id: &str, mut payload: Value) {
        record_history(&self.store, session_id, name, &payload);
        payload["sessionId"] = session_id.into();
        (self.emit)(AppEvent { name, payload });
    }
}

/// Saves an event to the session's chat history if it belongs there. A failure is
/// logged; the live chat still gets the event.
fn record_history(store: &Mutex<Store>, session_id: &str, name: &str, payload: &Value) {
    if !history::keep(name, payload) {
        return;
    }
    let saved = with_store(store, |st| {
        st.append_history(session_id, name, &history::compact(payload))
    });
    if let Err(e) = saved {
        eprintln!("[session {session_id}] could not save chat history: {e}");
    }
}

fn with_store<T>(store: &Mutex<Store>, f: impl FnOnce(&Store) -> AppResult<T>) -> AppResult<T> {
    f(&*lock(store)?)
}

fn lock<T>(m: &Mutex<T>) -> AppResult<MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| AppError::Invalid("internal lock poisoned".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::status;
    use crate::git::test_support::temp_repo;
    use crate::process::test_support::FakeCli;
    use crate::store::NewSession;
    use std::sync::mpsc::{self, Receiver};

    const WAIT: Duration = Duration::from_secs(5);

    struct Harness {
        manager: SessionManager,
        store: Arc<Mutex<Store>>,
        events: Receiver<AppEvent>,
        launches: Arc<Mutex<Vec<Launch>>>,
        fakes: Arc<Mutex<Vec<FakeCli>>>,
        session_id: String,
        _repo: tempfile::TempDir,
    }

    /// A manager whose launches replay `fixtures` in order, over a session whose
    /// worktree is a throwaway repository.
    fn harness(fixtures: &[&'static str]) -> Harness {
        let repo = temp_repo("main");
        let store = Store::open_in_memory().unwrap();
        let r = store.insert_repository("C:\\repo", "repo", "main").unwrap();
        let session = store
            .insert_session(&NewSession {
                repo_id: &r.id,
                title: "t",
                branch_name: "main",
                base_branch: "main",
                worktree_path: &repo.path().to_string_lossy(),
                status: "IDLE",
                working_mode: "default",
                copied_files: &[],
            })
            .unwrap();
        let store = Arc::new(Mutex::new(store));

        let launches = Arc::new(Mutex::new(Vec::new()));
        let fakes = Arc::new(Mutex::new(Vec::new()));
        let queue = Arc::new(Mutex::new(fixtures.to_vec()));
        let (l, f) = (launches.clone(), fakes.clone());
        let launcher: Launcher = Box::new(move |launch: &Launch| {
            l.lock().unwrap().push(launch.clone());
            let mut q = queue.lock().unwrap();
            if q.is_empty() {
                return Err(AppError::Invalid("no fixture left".into()));
            }
            let (fake, conn) = FakeCli::replay(q.remove(0));
            f.lock().unwrap().push(fake);
            Ok(conn)
        });
        let (tx, events) = mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emitter = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        Harness {
            manager: SessionManager::new(store.clone(), launcher, emit),
            store,
            events,
            launches,
            fakes,
            session_id: session.id,
            _repo: repo,
        }
    }

    impl Harness {
        fn until(&self, what: &str, pred: impl Fn(&AppEvent) -> bool) -> Vec<AppEvent> {
            let mut seen = Vec::new();
            loop {
                match self.events.recv_timeout(WAIT) {
                    Ok(e) => {
                        let done = pred(&e);
                        seen.push(e);
                        if done {
                            return seen;
                        }
                    }
                    Err(_) => panic!(
                        "timed out waiting for {what}; saw {:#?}",
                        seen.iter()
                            .map(|e| (e.name, &e.payload))
                            .collect::<Vec<_>>()
                    ),
                }
            }
        }

        fn until_named(&self, name: &str) -> AppEvent {
            self.until(name, |e| e.name == name).pop().unwrap()
        }

        fn open_attention(&self) -> Vec<attention::AttentionItem> {
            self.store.lock().unwrap().open_attention().unwrap()
        }

        fn session(&self) -> crate::store::Session {
            self.store
                .lock()
                .unwrap()
                .get_session(&self.session_id)
                .unwrap()
        }
    }

    #[test]
    fn first_message_starts_a_new_conversation_and_records_the_turn() {
        let h = harness(&["basic"]);
        h.manager
            .send_message(
                &h.session_id,
                "Reply with exactly the word: pineapple",
                false,
            )
            .unwrap();
        let info = h.until_named("session-info");
        assert!(info.payload["info"]["commands"].is_array());
        assert!(info.payload["info"].get("account").is_none());

        let seen = h.until("turn", |e| e.name == "session-turn");
        assert!(
            seen.iter()
                .any(|e| e.name == "session-stream" && e.payload["event"]["type"] == "stream")
        );
        let turn = seen.last().unwrap();
        assert_eq!(turn.payload["sessionId"], h.session_id.as_str());
        assert_eq!(turn.payload["result"]["result"], "pineapple");
        h.until("idle", |e| {
            e.name == "session-status" && e.payload["status"] == "IDLE"
        });

        let s = h.session();
        assert_eq!(s.status, status::IDLE);
        assert!(s.cost_usd > 0.0);
        assert!(s.conversation_started);
        assert_eq!(
            h.launches.lock().unwrap()[0],
            Launch {
                worktree: PathBuf::from(&s.worktree_path),
                claude_session_id: s.claude_session_id.clone(),
                permission_mode: "default".into(),
                resume: false,
            }
        );
    }

    #[test]
    fn a_turn_is_saved_to_the_chat_history() {
        let h = harness(&["basic"]);
        h.manager
            .send_message(&h.session_id, "Reply with exactly the word: pineapple", false)
            .unwrap();
        h.until_named("session-turn");
        h.manager.stop(&h.session_id).unwrap();
        h.until_named("session-exited");

        let store = h.store.lock().unwrap();
        let rows = store.chat_history(&h.session_id, store.history_cutoff().unwrap()).unwrap();
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names.first(), Some(&history::USER_MESSAGE));
        assert_eq!(rows[0].payload["text"], "Reply with exactly the word: pineapple");
        assert_eq!(names.last(), Some(&"session-turn"), "a normal stop isn't saved: {names:?}");
        let types: Vec<&str> = rows
            .iter()
            .filter(|r| r.name == "session-stream")
            .filter_map(|r| r.payload["event"]["type"].as_str())
            .collect();
        assert!(types.contains(&"assistant"), "{types:?}");
        assert!(types.iter().all(|t| *t == "assistant" || *t == "user"), "no deltas: {types:?}");
        assert!(rows.iter().all(|r| r.payload.get("sessionId").is_none()));

        // Rows after the cutoff are left for the live chat.
        assert!(store.chat_history(&h.session_id, rows[0].id).unwrap().len() == 1);
    }

    #[test]
    fn a_stopped_session_resumes_on_the_next_message() {
        let h = harness(&["basic", "resume"]);
        h.manager
            .send_message(&h.session_id, "first", false)
            .unwrap();
        h.until_named("session-turn");
        h.manager.stop(&h.session_id).unwrap();
        assert!(!h.manager.is_running(&h.session_id));
        h.until_named("session-exited");

        h.manager
            .send_message(&h.session_id, "second", false)
            .unwrap();
        h.until_named("session-turn");
        let launches = h.launches.lock().unwrap();
        assert!(!launches[0].resume);
        assert!(launches[1].resume);
        assert_eq!(launches[0].claude_session_id, launches[1].claude_session_id);
    }

    #[test]
    fn plan_mode_and_permissions_round_trip() {
        let h = harness(&["plan"]);
        h.manager.set_working_mode(&h.session_id, "auto").unwrap();
        h.manager
            .send_message(&h.session_id, "plan it", true)
            .unwrap();
        assert_eq!(h.launches.lock().unwrap()[0].permission_mode, "plan");

        let pending = h.until("permission", |e| {
            e.name == "attention-changed" && e.payload["item"]["resolvedAt"].is_null()
        });
        let item = &pending.last().unwrap().payload["item"];
        assert_eq!(item["payload"]["toolName"], "ExitPlanMode");
        let item_id = item["id"].as_str().unwrap().to_string();
        let request_id = item["requestId"].as_str().unwrap().to_string();
        // Regression: the status event used to be sent before the status was saved, so
        // reading the store on the event could see the old status.
        h.until("awaiting user", |e| {
            e.name == "session-status" && e.payload["status"] == "AWAITING_USER"
        });
        assert_eq!(h.session().status, status::AWAITING_USER);
        let open = h.open_attention();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].kind, attention::kind::PERMISSION);
        assert_eq!(open[0].request_id.as_deref(), Some(request_id.as_str()));
        assert_eq!(open[0].summary, "Approve the plan");

        // A plan approval is a permission, not a question.
        let answers = Decision::Answer([("q".to_string(), "a".to_string())].into());
        assert!(h.manager.respond_permission(&item_id, answers).is_err());

        h.manager
            .respond_permission(&item_id, Decision::AllowOnce)
            .unwrap();
        let item = h.until_named("attention-changed");
        assert_eq!(item.payload["item"]["id"], item_id.as_str());
        assert!(item.payload["item"]["resolvedAt"].is_string());
        assert!(h.open_attention().is_empty());
        let again = h.manager.respond_permission(&item_id, Decision::AllowOnce);
        assert!(again.unwrap_err().to_string().contains("already been answered"));
        h.until_named("session-turn");
        let sent = h.fakes.lock().unwrap()[0].sent_json();
        assert!(
            sent.iter()
                .any(|v| v["request"]["subtype"] == "set_permission_mode"
                    && v["request"]["mode"] == "auto")
        );
    }

    #[test]
    fn a_crash_marks_the_session_as_an_error_and_the_next_message_resumes() {
        let h = harness(&["basic", "resume"]);
        h.manager
            .send_message(&h.session_id, "first", false)
            .unwrap();
        h.until_named("session-turn");
        h.fakes.lock().unwrap()[0].crash();
        let exited = h.until_named("session-exited");
        assert!(exited.payload["error"].is_string());
        h.until("error status", |e| {
            e.name == "session-status" && e.payload["status"] == "ERROR"
        });
        assert_eq!(h.session().status, status::ERROR);
        assert!(!h.manager.is_running(&h.session_id));
        let open = h.open_attention();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].kind, attention::kind::ERROR);

        h.manager
            .send_message(&h.session_id, "again", false)
            .unwrap();
        h.until_named("session-turn");
        assert!(h.launches.lock().unwrap()[1].resume);
        assert!(h.open_attention().is_empty(), "running again clears the error");
    }

    #[test]
    fn a_failed_launch_is_an_error_not_a_silent_stall() {
        let h = harness(&[]);
        let err = h
            .manager
            .send_message(&h.session_id, "hi", false)
            .unwrap_err();
        assert!(err.to_string().contains("could not start the agent"));
        h.until_named("session-problem");
        assert_eq!(h.session().status, status::ERROR);
        assert!(!h.manager.is_running(&h.session_id));
        let item = h.until_named("attention-changed");
        assert_eq!(item.payload["item"]["kind"], "ERROR");
        assert!(
            item.payload["item"]["summary"]
                .as_str()
                .unwrap()
                .starts_with("Could not start the agent")
        );
    }

    #[test]
    fn commands_need_a_running_session() {
        let h = harness(&[]);
        assert!(h.manager.interrupt(&h.session_id).is_err());
        assert!(h.manager.respond_permission("no-such-item", Decision::AllowOnce).is_err());
        let item = h
            .store
            .lock()
            .unwrap()
            .insert_attention(
                &h.session_id,
                &attention::NewItem {
                    kind: attention::kind::PERMISSION,
                    summary: "Run: ls".into(),
                    payload: Value::Null,
                    request_id: Some("r".into()),
                },
            )
            .unwrap();
        let err = h.manager.respond_permission(&item.id, Decision::AllowOnce).unwrap_err();
        assert!(err.to_string().contains("isn't running"));
        // Stopping something that isn't running is fine.
        h.manager.stop(&h.session_id).unwrap();
    }

    #[test]
    fn working_mode_is_validated_and_saved_without_a_process() {
        let h = harness(&[]);
        h.manager
            .set_working_mode(&h.session_id, "acceptEdits")
            .unwrap();
        assert_eq!(h.session().working_mode, "acceptEdits");
        assert!(h.manager.set_working_mode(&h.session_id, "plan").is_err());
        assert!(h.manager.set_working_mode(&h.session_id, "manual").is_err());
    }

    #[test]
    fn stop_all_ends_every_process() {
        let h = harness(&["basic"]);
        h.manager.send_message(&h.session_id, "hi", false).unwrap();
        h.until_named("session-turn");
        h.manager.stop_all();
        assert!(!h.manager.is_running(&h.session_id));
        h.until_named("session-exited");
    }

    /// What the frontend receives for each recorded session, with the user actions
    /// that drove it, saved to `src/chat/fixtures/` for the TypeScript tests. This test
    /// fails if those files are out of date; set AGENT_STUDIO_UPDATE_FIXTURES=1 to
    /// rewrite them.
    #[test]
    fn frontend_fixtures_are_current() {
        let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "src", "chat", "fixtures"]
            .iter()
            .collect();
        let update = std::env::var_os("AGENT_STUDIO_UPDATE_FIXTURES").is_some();
        let mut stale = Vec::new();
        for name in ["basic", "permissions", "interrupt", "plan", "question"] {
            let recorded = record_frontend_events(name);
            let text = serde_json::to_string_pretty(&recorded).unwrap() + "\n";
            let path = dir.join(format!("{name}.json"));
            if update {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&path, &text).unwrap();
            } else if !fixture_matches(std::fs::read_to_string(&path).ok().as_deref(), &text) {
                stale.push(name);
            }
        }
        assert!(
            stale.is_empty(),
            "frontend fixtures out of date: {stale:?}. Run with AGENT_STUDIO_UPDATE_FIXTURES=1."
        );
    }

    /// A checkout with CRLF line endings holds the same content.
    fn fixture_matches(on_disk: Option<&str>, expected: &str) -> bool {
        on_disk.is_some_and(|t| t.replace("\r\n", "\n") == expected)
    }

    #[test]
    fn fixture_comparison_ignores_crlf_checkouts() {
        // Regression: the CRLF -> LF replacement was written with literal line breaks,
        // so it replaced "\n" with "\n" and a CRLF checkout always looked stale.
        assert!(fixture_matches(Some("[\r\n  1\r\n]\r\n"), "[\n  1\n]\n"));
        assert!(!fixture_matches(Some("[\n  2\n]\n"), "[\n  1\n]\n"));
        assert!(!fixture_matches(None, "[]\n"));
    }

    /// Drives one recorded session like a user would and returns every event, in order,
    /// with the user's actions (`user-send`, `user-answer`, `user-interrupt`) between them.
    fn record_frontend_events(fixture: &'static str) -> Vec<Value> {
        let h = harness(&[fixture]);
        let mut log: Vec<Value> = Vec::new();
        let id = h.session_id.clone();
        // Attention item ids and times differ on every run; number the ids in order of
        // appearance and fix the times, so the files only change when behavior does.
        let item_ids = std::cell::RefCell::new(HashMap::<String, String>::new());
        let record = |e: AppEvent| {
            let mut v = e.payload;
            v["sessionId"] = "s1".into();
            if e.name == "session-info" {
                v["info"] = json!({});
            }
            if let Some(item) = v.get_mut("item").and_then(Value::as_object_mut) {
                let mut ids = item_ids.borrow_mut();
                let n = ids.len() + 1;
                let id = item["id"].as_str().unwrap_or_default().to_string();
                item["id"] = ids.entry(id).or_insert_with(|| format!("item-{n}")).clone().into();
                item["sessionId"] = "s1".into();
                item["createdAt"] = "2026-01-01T00:00:00.000Z".into();
                if item["resolvedAt"].is_string() {
                    item["resolvedAt"] = "2026-01-01T00:00:01.000Z".into();
                }
            }
            v["name"] = e.name.into();
            v
        };
        let send = |log: &mut Vec<Value>, text: &str, plan: bool| {
            log.push(json!({ "name": "user-send", "text": text }));
            h.manager.send_message(&id, text, plan).unwrap();
        };
        // Answers by the item id the log shows, which stands for the real one.
        let answer = |log: &mut Vec<Value>, item_id: &str, decision: Decision, label: &str| {
            log.push(json!({ "name": "user-answer", "itemId": item_id, "answer": label }));
            let real = item_ids
                .borrow()
                .iter()
                .find(|(_, shown)| shown.as_str() == item_id)
                .map(|(real, _)| real.clone())
                .unwrap();
            h.manager.respond_permission(&real, decision).unwrap();
        };
        // Reads events into the log until one matches; returns it.
        let wait = |log: &mut Vec<Value>, pred: &dyn Fn(&Value) -> bool| -> Value {
            loop {
                let e = h.events.recv_timeout(WAIT).expect("event");
                let v = record(e);
                log.push(v.clone());
                if pred(&v) {
                    return v;
                }
            }
        };
        let is = |name: &'static str| move |v: &Value| v["name"] == name;
        let pending = |v: &Value| v["name"] == "attention-changed" && v["item"]["resolvedAt"].is_null();
        let item_id = |v: &Value| v["item"]["id"].as_str().unwrap().to_string();

        match fixture {
            "basic" => {
                send(&mut log, "Reply with exactly the word: pineapple", false);
                wait(&mut log, &is("session-turn"));
            }
            "permissions" => {
                send(&mut log, "Create a.txt containing: a", false);
                send(&mut log, "Create b.txt containing: b", false);
                let p = wait(&mut log, &pending);
                answer(
                    &mut log,
                    &item_id(&p),
                    Decision::AllowForSession,
                    "allowForSession",
                );
                wait(&mut log, &is("session-turn"));
                wait(&mut log, &is("session-turn"));
                send(&mut log, "Run git add a.txt", false);
                let p = wait(&mut log, &pending);
                let deny = "Not now. Tell me you were denied and stop.";
                answer(
                    &mut log,
                    &item_id(&p),
                    Decision::Deny(deny.into()),
                    "deny",
                );
                wait(&mut log, &is("session-turn"));
            }
            "interrupt" => {
                send(
                    &mut log,
                    "Write a 600-word story about a lighthouse.",
                    false,
                );
                wait(&mut log, &|v: &Value| {
                    v["event"]["event"]["type"] == "textDelta"
                });
                log.push(json!({ "name": "user-interrupt" }));
                h.manager.interrupt(&id).unwrap();
                wait(&mut log, &is("session-turn"));
                send(&mut log, "Reply with exactly the word: still-here", false);
                wait(&mut log, &is("session-turn"));
            }
            "plan" => {
                h.manager.set_working_mode(&id, "auto").unwrap();
                send(
                    &mut log,
                    "Plan how to create notes.txt, then create it.",
                    true,
                );
                let p = wait(&mut log, &pending);
                answer(&mut log, &item_id(&p), Decision::AllowOnce, "allowOnce");
                wait(&mut log, &is("session-turn"));
            }
            "question" => {
                send(&mut log, "Ask me which color I prefer.", false);
                let p = wait(&mut log, &pending);
                let q = p["item"]["payload"]["input"]["questions"][0]["question"]
                    .as_str()
                    .unwrap()
                    .to_string();
                let answers = [(q, "Blue".to_string())].into();
                answer(&mut log, &item_id(&p), Decision::Answer(answers), "Blue");
                wait(&mut log, &is("session-turn"));
            }
            other => panic!("no script for {other}"),
        }
        h.manager.stop(&id).unwrap();
        wait(&mut log, &is("session-exited"));
        // Anything emitted after the exit (e.g. the final status).
        while let Ok(e) = h.events.recv_timeout(Duration::from_millis(200)) {
            log.push(record(e));
        }
        log
    }
}
