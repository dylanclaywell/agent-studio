//! What a session's agent reports, as the app records it: the [`Update`]s that hooks and
//! the transcript produce for a session running in a terminal (see `hooks.rs`) are saved
//! to the store and passed on to the frontend as events. Independent of Tauri; `lib.rs`
//! supplies the event emitter.

use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::store::Store;
use crate::{attention, reviews};

/// An event for the frontend: a name (e.g. `session-status`) and a JSON payload.
#[derive(Debug, Clone)]
pub struct AppEvent {
    pub name: &'static str,
    pub payload: Value,
}

pub type Emitter = Arc<dyn Fn(AppEvent) + Send + Sync>;

/// Session statuses (design doc §4).
pub mod status {
    pub const PLANNING: &str = "PLANNING";
    pub const RUNNING: &str = "RUNNING";
    pub const AWAITING_USER: &str = "AWAITING_USER";
    pub const NEEDS_REVIEW: &str = "NEEDS_REVIEW";
    pub const IDLE: &str = "IDLE";
    pub const ERROR: &str = "ERROR";
}

/// A permission, question or plan approval the agent is waiting on, as an attention
/// item's payload.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    pub request_id: String,
    pub tool_name: String,
    pub display_name: Option<String>,
    pub input: Value,
    pub description: Option<String>,
    pub permission_suggestions: Vec<Value>,
    pub tool_use_id: Option<String>,
}

/// Something the agent did that the app records.
#[derive(Debug, Clone)]
pub enum Update {
    Status(&'static str),
    /// The agent's permission mode changed.
    Mode(String),
    PermissionPending(PermissionRequest),
    PermissionResolved {
        request_id: String,
    },
    /// The user's message (or one the app sent for them) started a turn.
    TurnStarted {
        text: String,
    },
    /// A turn ended, with its final reply (none if it was cut short).
    TurnEnded {
        reply: Option<String>,
    },
    /// A turn ended in an error the user should see (an attention item).
    TurnFailed(String),
    /// The terminal switched to another conversation (`/clear` or `/resume`), with this
    /// Claude session ID.
    ConversationChanged(String),
}

/// Saves each update for the session to the store and passes it on to the frontend.
/// Each is saved before it's sent, so a listener that reloads from the store on an
/// event sees what the event says.
pub fn recorder(store: Arc<Mutex<Store>>, emit: Emitter, session_id: &str) -> impl FnMut(Update) + Send + 'static {
    let id = session_id.to_string();
    let mut status: &'static str = status::IDLE;
    move |update| {
        let send = |name, mut payload: Value| {
            payload["sessionId"] = id.clone().into();
            emit(AppEvent { name, payload });
        };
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
            // Reported as attention items (below).
            Update::PermissionPending(_) | Update::PermissionResolved { .. } | Update::TurnFailed(_) => Ok(()),
            // Saved for the next launch, unless another session owns it (an item).
            Update::ConversationChanged(claude_id) => with_store(&store, |st| {
                let owner = st.switch_conversation(&id, &claude_id)?;
                attention::conversation_switched(st, &id, owner.as_ref())
            })
            .map(|items| {
                for item in items {
                    send("attention-changed", json!({ "item": item }));
                }
            }),
            // Review comments carried by this turn's message are what it should answer.
            Update::TurnStarted { text } => with_store(&store, |st| reviews::turn_started(st, &id, &text)),
            Update::TurnEnded { reply } => {
                // Replies to review comments, saved before the turn is announced so the
                // review view reloads them on it.
                let r = with_store(&store, |st| reviews::turn_ended(st, &id, reply.as_deref()));
                send("session-turn", json!({}));
                r
            }
        };
        let attention = attention.map(|items| {
            for item in items {
                send("attention-changed", json!({ "item": item }));
            }
        });
        if let Err(e) = saved.and(attention) {
            eprintln!("[session {id}] could not save session state: {e}");
        }
    }
}

fn with_store<T>(store: &Mutex<Store>, f: impl FnOnce(&Store) -> AppResult<T>) -> AppResult<T> {
    let store = store
        .lock()
        .map_err(|_| AppError::Invalid("internal lock poisoned".into()))?;
    f(&store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewSession;
    use std::sync::mpsc;

    fn setup() -> (Arc<Mutex<Store>>, String, Emitter, mpsc::Receiver<AppEvent>) {
        let store = Store::open_in_memory().unwrap();
        let r = store.insert_repository("C:\\repo", "repo", "main").unwrap();
        let s = store
            .insert_session(&NewSession {
                repo_id: &r.id,
                title: "t",
                branch_name: "b",
                base_branch: "main",
                worktree_path: "C:\\repo\\.claude\\worktrees\\b",
                status: status::IDLE,
                working_mode: "default",
                copied_files: &[],
            })
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emitter = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        (Arc::new(Mutex::new(store)), s.id, emit, rx)
    }

    #[test]
    fn status_and_mode_are_saved_then_sent() {
        let (store, id, emit, rx) = setup();
        let mut record = recorder(store.clone(), emit, &id);
        record(Update::Status(status::RUNNING));
        record(Update::Mode("plan".into()));
        let session = store.lock().unwrap().get_session(&id).unwrap();
        assert_eq!(session.status, status::RUNNING);
        assert_eq!(session.current_mode.as_deref(), Some("plan"));
        let events: Vec<_> = rx.try_iter().collect();
        assert_eq!(events[0].name, "session-status");
        assert_eq!(events[0].payload, json!({ "status": "RUNNING", "sessionId": id }));
        assert_eq!(events[1].name, "session-mode");
        assert_eq!(events[1].payload["mode"], "plan");
    }

    #[test]
    fn a_new_conversation_is_saved_for_the_next_launch() {
        let (store, id, emit, _rx) = setup();
        let mut record = recorder(store.clone(), emit, &id);
        record(Update::ConversationChanged("after-clear".into()));
        assert_eq!(store.lock().unwrap().get_session(&id).unwrap().claude_session_id, "after-clear");
    }

    #[test]
    fn another_sessions_conversation_is_an_item_until_the_terminal_leaves_it() {
        let (store, id, emit, rx) = setup();
        let other = {
            let st = store.lock().unwrap();
            let s = st.get_session(&id).unwrap();
            st.insert_session(&crate::store::NewSession {
                repo_id: &s.repo_id,
                title: "login-fix",
                branch_name: "login-fix",
                base_branch: "main",
                worktree_path: "C:\\repo\\.claude\\worktrees\\login-fix",
                status: status::IDLE,
                working_mode: "default",
                copied_files: &[],
            })
            .unwrap()
        };
        let mut record = recorder(store.clone(), emit, &id);
        record(Update::ConversationChanged(other.claude_session_id.clone()));
        let open = store.lock().unwrap().open_attention().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].kind, attention::kind::FOREIGN_CONVERSATION);
        assert_eq!(open[0].summary, "/resume opened login-fix's conversation");
        assert_eq!(open[0].payload, json!({ "owner": "login-fix" }));
        assert!(attention::is_blocking(&open[0].kind));
        assert_ne!(store.lock().unwrap().get_session(&id).unwrap().claude_session_id, other.claude_session_id);

        // `/resume` back to a conversation of its own.
        record(Update::ConversationChanged("its-own".into()));
        assert!(store.lock().unwrap().open_attention().unwrap().is_empty());
        let changes = rx.try_iter().filter(|e| e.name == "attention-changed").count();
        assert_eq!(changes, 2, "opened, then resolved");
    }

    #[test]
    fn requests_and_failures_are_attention_items() {
        let (store, id, emit, rx) = setup();
        let mut record = recorder(store.clone(), emit, &id);
        record(Update::PermissionPending(PermissionRequest {
            request_id: "hook-1".into(),
            tool_name: "Bash".into(),
            display_name: None,
            input: json!({ "command": "ls" }),
            description: None,
            permission_suggestions: vec![],
            tool_use_id: None,
        }));
        record(Update::PermissionResolved { request_id: "hook-1".into() });
        record(Update::TurnFailed("The agent's turn failed: overloaded".into()));
        let items: Vec<_> = rx.try_iter().filter(|e| e.name == "attention-changed").collect();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].payload["item"]["payload"]["toolName"], "Bash");
        assert!(!items[1].payload["item"]["resolvedAt"].is_null());
        let open = store.lock().unwrap().open_attention().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].kind, attention::kind::ERROR);
    }

    #[test]
    fn a_turn_end_is_announced_after_its_replies_are_saved() {
        let (store, id, emit, rx) = setup();
        let mut record = recorder(store, emit, &id);
        record(Update::TurnStarted { text: "hello".into() });
        record(Update::TurnEnded { reply: Some("[REVIEW REPLY]\nC1: done\n[/REVIEW REPLY]".into()) });
        let turn = rx.try_iter().find(|e| e.name == "session-turn").unwrap();
        assert_eq!(turn.payload["sessionId"], id.as_str());
    }
}
