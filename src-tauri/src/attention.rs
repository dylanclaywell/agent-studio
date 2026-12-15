//! Attention items: things waiting on the user, one row each, tied to a session. Every
//! session update goes through `apply` (see `sessions::recorder`), which creates and
//! resolves items; the dashboard is ordered by the open ones. See the design doc, §5.1.

use serde::Serialize;
use serde_json::Value;

use crate::error::AppResult;
use crate::sessions::{PermissionRequest, Update, status};
use crate::store::{Session, Store};

pub mod kind {
    /// The agent is blocked on a tool permission (including plan approval).
    pub const PERMISSION: &str = "PERMISSION";
    /// The agent asked the user something with the `AskUserQuestion` tool.
    pub const QUESTION: &str = "QUESTION";
    pub const ERROR: &str = "ERROR";
    /// A turn ended with changes in the worktree.
    pub const REVIEW_READY: &str = "REVIEW_READY";
    /// The terminal opened (`/resume`) a conversation another session owns. Its input
    /// is blocked until it restarts on its own.
    pub const FOREIGN_CONVERSATION: &str = "FOREIGN_CONVERSATION";
}

/// Lower is more urgent.
pub fn priority(kind: &str) -> i64 {
    match kind {
        kind::PERMISSION => 1,
        kind::QUESTION => 2,
        kind::ERROR | kind::FOREIGN_CONVERSATION => 3,
        _ => 4,
    }
}

/// Blocking items stop the agent until the user acts, and are worth a notification.
pub fn is_blocking(kind: &str) -> bool {
    priority(kind) <= 3
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttentionItem {
    pub id: String,
    pub session_id: String,
    pub kind: String,
    pub priority: i64,
    pub summary: String,
    /// For permissions and questions, the request.
    pub payload: Value,
    /// The CLI request this item answers, for permissions and questions.
    pub request_id: Option<String>,
    pub created_at: String,
    pub resolved_at: Option<String>,
}

pub struct NewItem {
    pub kind: &'static str,
    pub summary: String,
    pub payload: Value,
    pub request_id: Option<String>,
}

impl NewItem {
    fn simple(kind: &'static str, summary: impl Into<String>) -> NewItem {
        NewItem {
            kind,
            summary: summary.into(),
            payload: Value::Null,
            request_id: None,
        }
    }
}

/// The item for a permission request: a question for `AskUserQuestion`, otherwise a
/// permission.
pub fn for_permission(req: &PermissionRequest) -> NewItem {
    let kind = if req.tool_name == "AskUserQuestion" {
        kind::QUESTION
    } else {
        kind::PERMISSION
    };
    NewItem {
        kind,
        summary: summarize(req),
        payload: serde_json::to_value(req).unwrap_or(Value::Null),
        request_id: Some(req.request_id.clone()),
    }
}

/// A one-line description of what the agent wants, for the dashboard and notifications.
fn summarize(req: &PermissionRequest) -> String {
    let input = |key: &str| req.input.get(key).and_then(Value::as_str);
    let file = |key: &str| {
        input(key).map(|p| {
            p.rsplit(['/', '\\'])
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or(p)
                .to_string()
        })
    };
    match req.tool_name.as_str() {
        "AskUserQuestion" => {
            let questions = req.input.get("questions").and_then(Value::as_array);
            let first = questions
                .and_then(|q| q.first())
                .and_then(|q| q.get("question"))
                .and_then(Value::as_str);
            match (first, questions.map_or(0, Vec::len)) {
                (Some(q), n) if n > 1 => format!("{} (+{} more)", one_line(q), n - 1),
                (Some(q), _) => one_line(q),
                (None, _) => "The agent has a question".into(),
            }
        }
        "ExitPlanMode" => "Approve the plan".into(),
        "Bash" => match input("command") {
            Some(c) => format!("Run: {}", one_line(c)),
            None => "Run a command".into(),
        },
        "Write" => format!("Write {}", file("file_path").unwrap_or_else(|| "a file".into())),
        "Edit" | "MultiEdit" => {
            format!("Edit {}", file("file_path").unwrap_or_else(|| "a file".into()))
        }
        "NotebookEdit" => format!(
            "Edit {}",
            file("notebook_path").unwrap_or_else(|| "a notebook".into())
        ),
        crate::staged::PERMISSION_NAME => match input("title") {
            Some(t) => format!("Stage a session: {}", one_line(t)),
            None => "Stage a session".into(),
        },
        _ => {
            let name = req.display_name.as_deref().unwrap_or(&req.tool_name);
            format!("Use {name}")
        }
    }
}

/// The first line, shortened to fit a dashboard row.
fn one_line(s: &str) -> String {
    const MAX: usize = 100;
    let line = s.trim().lines().next().unwrap_or("");
    let more = line.chars().count() > MAX || s.trim().lines().nth(1).is_some();
    let short: String = line.chars().take(MAX).collect();
    if more { format!("{short}…") } else { short }
}

/// Updates the session's attention items for an update, and returns the items
/// that changed (created or resolved), for the `attention-changed` event.
pub fn apply(store: &Store, session_id: &str, update: &Update) -> AppResult<Vec<AttentionItem>> {
    let mut changed = Vec::new();
    match update {
        Update::PermissionPending(req) => {
            changed.push(store.insert_attention(session_id, &for_permission(req))?);
        }
        Update::PermissionResolved { request_id } => {
            changed.extend(store.resolve_attention_for_request(session_id, request_id)?);
        }
        Update::Status(s) => match *s {
            // The agent is working again: whatever it reported before is out of date.
            status::RUNNING | status::PLANNING => changed.extend(
                store.resolve_attention_of_kinds(session_id, &[kind::ERROR, kind::REVIEW_READY])?,
            ),
            status::NEEDS_REVIEW => {
                if store.open_attention_of_kind(session_id, kind::REVIEW_READY)?.is_none() {
                    changed.push(store.insert_attention(
                        session_id,
                        &NewItem::simple(kind::REVIEW_READY, "Changes ready to review"),
                    )?);
                }
            }
            // The turn ended with no changes (e.g. the agent undid them).
            status::IDLE => changed
                .extend(store.resolve_attention_of_kinds(session_id, &[kind::REVIEW_READY])?),
            _ => {}
        },
        Update::TurnFailed(message) => changed.extend(error(store, session_id, message)?),
        _ => {}
    }
    Ok(changed)
}

/// Records an error, replacing the session's earlier open one, if any.
pub fn error(store: &Store, session_id: &str, summary: &str) -> AppResult<Vec<AttentionItem>> {
    let mut changed = store.resolve_attention_of_kinds(session_id, &[kind::ERROR])?;
    changed.push(store.insert_attention(session_id, &NewItem::simple(kind::ERROR, summary))?);
    Ok(changed)
}

/// The terminal switched conversations: if it's in one `owner` owns, that's an item;
/// otherwise an earlier one is resolved.
pub fn conversation_switched(store: &Store, session_id: &str, owner: Option<&Session>) -> AppResult<Vec<AttentionItem>> {
    let mut changed = store.resolve_attention_of_kinds(session_id, &[kind::FOREIGN_CONVERSATION])?;
    if let Some(owner) = owner {
        let name = owner_name(store, session_id, owner)?;
        let item = NewItem {
            payload: serde_json::json!({ "owner": name }),
            ..NewItem::simple(kind::FOREIGN_CONVERSATION, format!("/resume opened {name}'s conversation"))
        };
        changed.push(store.insert_attention(session_id, &item)?);
    }
    Ok(changed)
}

/// The other session, named so it can't be mistaken for this one: every project
/// manager has the same title, and branch names repeat across repositories.
fn owner_name(store: &Store, session_id: &str, owner: &Session) -> AppResult<String> {
    let repo = store.get_repository(&owner.repo_id)?.name;
    if crate::pm::is_pm(owner) {
        return Ok(format!("the {repo} project manager"));
    }
    let same_repo = store.get_session(session_id)?.repo_id == owner.repo_id;
    Ok(if same_repo { owner.branch_name.clone() } else { format!("{} in {repo}", owner.branch_name) })
}

/// Run at startup. No agent survived, so open permissions and questions can't be
/// answered any more, no terminal is in another session's conversation, and sessions
/// that were live get an error item.
pub fn recover(store: &Store) -> AppResult<()> {
    store.resolve_all_attention_of_kinds(&[kind::PERMISSION, kind::QUESTION, kind::FOREIGN_CONVERSATION])?;
    for id in store.recover_interrupted_sessions()? {
        error(
            store,
            &id,
            "Interrupted when the app closed. Start the agent to resume.",
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::NewSession;
    use serde_json::json;

    fn request(tool: &str, input: Value) -> PermissionRequest {
        PermissionRequest {
            request_id: "req-1".into(),
            tool_name: tool.into(),
            display_name: None,
            input,
            description: None,
            permission_suggestions: vec![],
            tool_use_id: None,
        }
    }

    fn store_with_session(status: &str) -> (Store, String) {
        let store = Store::open_in_memory().unwrap();
        let r = store.insert_repository("C:\\repo", "repo", "main").unwrap();
        let s = store
            .insert_session(&NewSession {
                repo_id: &r.id,
                title: "t",
                branch_name: "b",
                base_branch: "main",
                worktree_path: "C:\\repo\\.claude\\worktrees\\b",
                status,
                working_mode: "default",
                copied_files: &[],
            })
            .unwrap();
        (store, s.id)
    }

    fn open_kinds(store: &Store) -> Vec<String> {
        store.open_attention().unwrap().into_iter().map(|i| i.kind).collect()
    }

    #[test]
    fn summaries_say_what_the_agent_wants() {
        let s = |tool, input| summarize(&request(tool, input));
        assert_eq!(s("Bash", json!({ "command": "git add a.txt" })), "Run: git add a.txt");
        assert_eq!(s("Bash", json!({ "command": "a\nb" })), "Run: a…");
        assert_eq!(s("Write", json!({ "file_path": "C:\\w\\src\\a.txt" })), "Write a.txt");
        assert_eq!(s("Edit", json!({ "file_path": "/w/src/main.rs" })), "Edit main.rs");
        assert_eq!(s("ExitPlanMode", json!({ "plan": "..." })), "Approve the plan");
        assert_eq!(s("WebFetch", json!({})), "Use WebFetch");
        assert_eq!(
            s(crate::staged::PERMISSION_NAME, json!({ "title": "Export reviews" })),
            "Stage a session: Export reviews"
        );
        assert_eq!(
            s("AskUserQuestion", json!({ "questions": [
                { "question": "Which color?" }, { "question": "Which size?" }
            ] })),
            "Which color? (+1 more)"
        );
        let long = s("Bash", json!({ "command": "x".repeat(300) }));
        assert_eq!(long.chars().count(), "Run: ".len() + 100 + 1);
        assert!(long.ends_with('…'));
    }

    #[test]
    fn ask_user_question_is_a_question_and_ranks_below_permissions() {
        let q = for_permission(&request("AskUserQuestion", json!({})));
        let p = for_permission(&request("Bash", json!({})));
        assert_eq!((q.kind, p.kind), (kind::QUESTION, kind::PERMISSION));
        assert!(priority(kind::PERMISSION) < priority(kind::QUESTION));
        assert!(priority(kind::QUESTION) < priority(kind::ERROR));
        assert!(priority(kind::ERROR) < priority(kind::REVIEW_READY));
        assert!(is_blocking(kind::ERROR) && !is_blocking(kind::REVIEW_READY));
    }

    #[test]
    fn a_permission_item_lives_until_the_request_is_resolved() {
        let (store, id) = store_with_session("RUNNING");
        let req = request("Bash", json!({ "command": "ls" }));
        let created = apply(&store, &id, &Update::PermissionPending(req.clone())).unwrap();
        assert_eq!(created.len(), 1);
        assert_eq!(created[0].request_id.as_deref(), Some("req-1"));
        assert_eq!(created[0].payload["toolName"], "Bash");
        assert_eq!(created[0].priority, 1);

        let resolved = apply(
            &store,
            &id,
            &Update::PermissionResolved { request_id: "req-1".into() },
        )
        .unwrap();
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].resolved_at.is_some());
        assert!(open_kinds(&store).is_empty());
    }

    #[test]
    fn review_ready_is_created_once_and_cleared_when_the_agent_works_again() {
        let (store, id) = store_with_session("RUNNING");
        let status = |s| apply(&store, &id, &Update::Status(s)).unwrap();
        assert_eq!(status(status::NEEDS_REVIEW).len(), 1);
        assert!(status(status::NEEDS_REVIEW).is_empty(), "no duplicate");
        assert_eq!(open_kinds(&store), [kind::REVIEW_READY]);
        assert_eq!(status(status::RUNNING).len(), 1);
        assert!(open_kinds(&store).is_empty());

        status(status::NEEDS_REVIEW);
        status(status::IDLE);
        assert!(open_kinds(&store).is_empty(), "no changes left to review");
    }

    #[test]
    fn a_failed_turn_is_an_error_until_the_agent_runs_again() {
        let (store, id) = store_with_session("RUNNING");
        let failed = |e: &str| Update::TurnFailed(e.into());
        apply(&store, &id, &failed("The agent's turn failed: overloaded")).unwrap();
        let changed = apply(&store, &id, &failed("The agent's turn failed: rate_limit")).unwrap();
        assert_eq!(changed.len(), 2, "the old error is replaced");
        let open = store.open_attention().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].summary, "The agent's turn failed: rate_limit");

        apply(&store, &id, &Update::Status(status::RUNNING)).unwrap();
        assert!(open_kinds(&store).is_empty());
    }

    #[test]
    fn the_other_session_is_named_so_it_cant_be_mistaken_for_this_one() {
        let (store, id) = store_with_session(status::IDLE);
        let this_repo = store.get_session(&id).unwrap().repo_id;
        let other = store.insert_repository("C:\\other", "other", "main").unwrap();
        let new = |repo_id, branch_name, worktree_path| NewSession {
            repo_id,
            title: "t",
            branch_name,
            base_branch: "main",
            worktree_path,
            status: status::IDLE,
            working_mode: "default",
            copied_files: &[],
        };
        let pm = store.insert_pm_session(&new(&this_repo, "main", "C:\\repo")).unwrap();
        let elsewhere = store.insert_session(&new(&other.id, "feat/1", "C:\\other\\wt")).unwrap();
        let summary = |owner: &Session| {
            let items = conversation_switched(&store, &id, Some(owner)).unwrap();
            items.last().unwrap().summary.clone()
        };
        assert_eq!(summary(&pm), "/resume opened the repo project manager's conversation");
        assert_eq!(summary(&elsewhere), "/resume opened feat/1 in other's conversation");
        assert_eq!(open_kinds(&store), [kind::FOREIGN_CONVERSATION], "one at a time");
        conversation_switched(&store, &id, None).unwrap();
        assert!(open_kinds(&store).is_empty());
    }

    #[test]
    fn recovery_drops_unanswerable_requests_and_flags_interrupted_sessions() {
        let (store, id) = store_with_session("AWAITING_USER");
        apply(&store, &id, &Update::PermissionPending(request("Bash", json!({})))).unwrap();
        recover(&store).unwrap();
        assert_eq!(open_kinds(&store), [kind::ERROR]);
        assert_eq!(store.get_session(&id).unwrap().status, status::ERROR);
    }
}
