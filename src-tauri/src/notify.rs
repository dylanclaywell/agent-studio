//! OS notifications for blocking attention items, finished turns (design doc §5.1) and
//! newly staged sessions. Independent of Tauri: `lib.rs` asks whether an
//! `attention-changed`, `session-status` or `staged-changed` event deserves a
//! notification, and shows it.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::attention;
use crate::error::AppResult;
use crate::sessions::status;
use crate::store::Store;

/// What a notification is about, which names it.
#[derive(Debug, PartialEq)]
pub enum Source {
    Session(String),
    Repository(String),
}

#[derive(Debug, PartialEq)]
pub struct Notice {
    pub source: Source,
    pub summary: String,
}

/// Remembers which items have notified, so each notifies at most once, and each
/// session's last status, to tell when a turn ends.
#[derive(Default)]
pub struct Notifier {
    notified: HashSet<String>,
    statuses: HashMap<String, String>,
}

impl Notifier {
    /// The notice to show for an `attention-changed` payload's item, if any: a newly
    /// opened blocking item (permission, question or error) while the app window isn't
    /// focused. A resolved item is forgotten.
    pub fn on_change(&mut self, item: &Value, window_focused: bool) -> Option<Notice> {
        let id = item["id"].as_str()?;
        if !item["resolvedAt"].is_null() {
            self.notified.remove(id);
            return None;
        }
        let kind = item["kind"].as_str()?;
        if window_focused || !attention::is_blocking(kind) || !self.notified.insert(id.into()) {
            return None;
        }
        Some(Notice {
            source: Source::Session(item["sessionId"].as_str()?.into()),
            summary: item["summary"].as_str().unwrap_or("Needs your attention").into(),
        })
    }

    /// The notice to show for a `session-status` payload, if any: the agent's turn
    /// ended (with or without changes) while the app window isn't focused. Failed turns
    /// notify as error items instead.
    pub fn on_status(&mut self, payload: &Value, window_focused: bool) -> Option<Notice> {
        let session_id = payload["sessionId"].as_str()?;
        let new = payload["status"].as_str()?;
        let old = self.statuses.insert(session_id.into(), new.into());
        let in_turn = |s: &str| [status::RUNNING, status::PLANNING, status::AWAITING_USER].contains(&s);
        if window_focused || !old.as_deref().is_some_and(in_turn) {
            return None;
        }
        let summary = match new {
            status::NEEDS_REVIEW => "Changes ready to review",
            status::IDLE => "The agent finished its turn",
            _ => return None,
        };
        Some(Notice { source: Source::Session(session_id.into()), summary: summary.into() })
    }
}

/// The notice to show for a `staged-changed` payload, if any: the project manager staged a
/// new session while the app window isn't focused. Updates and removals stay quiet.
pub fn on_staged(payload: &Value, window_focused: bool) -> Option<Notice> {
    let title = payload["added"].as_str()?;
    if window_focused {
        return None;
    }
    Some(Notice {
        source: Source::Repository(payload["repoId"].as_str()?.into()),
        summary: format!("Session staged: {title}"),
    })
}

/// How much is waiting on the user: open attention items and staged sessions.
pub fn waiting_count(store: &Store) -> AppResult<usize> {
    Ok(store.open_attention()?.len() + store.list_staged(None)?.len())
}

/// The window title, with how much is waiting on the user when anything is.
pub fn window_title(base: &str, waiting: usize) -> String {
    if waiting == 0 {
        base.into()
    } else {
        format!("({waiting}) {base}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: &str, kind: &str, resolved: bool) -> Value {
        json!({
            "id": id,
            "sessionId": "s1",
            "kind": kind,
            "summary": format!("{kind} {id}"),
            "resolvedAt": if resolved { json!("2026-01-01T00:00:00Z") } else { Value::Null },
        })
    }

    #[test]
    fn blocking_items_notify_once_while_the_window_is_in_the_background() {
        let mut n = Notifier::default();
        let notice = n.on_change(&item("a", "PERMISSION", false), false).unwrap();
        assert_eq!(notice, Notice { source: Source::Session("s1".into()), summary: "PERMISSION a".into() });
        assert!(n.on_change(&item("a", "PERMISSION", false), false).is_none(), "only once");
        assert!(n.on_change(&item("q", "QUESTION", false), false).is_some());
        assert!(n.on_change(&item("e", "ERROR", false), false).is_some());
    }

    #[test]
    fn ready_for_review_resolutions_and_a_focused_window_stay_quiet() {
        let mut n = Notifier::default();
        assert!(n.on_change(&item("r", "REVIEW_READY", false), false).is_none());
        assert!(n.on_change(&item("a", "PERMISSION", true), false).is_none());
        assert!(n.on_change(&item("b", "PERMISSION", false), true).is_none());
        assert!(n.on_change(&json!({ "kind": "ERROR" }), false).is_none(), "malformed");
    }

    #[test]
    fn a_resolved_item_is_forgotten() {
        let mut n = Notifier::default();
        n.on_change(&item("a", "ERROR", false), false).unwrap();
        n.on_change(&item("a", "ERROR", true), false);
        assert!(n.notified.is_empty());
    }

    fn status(s: &str) -> Value {
        json!({ "sessionId": "s1", "status": s })
    }

    #[test]
    fn a_finished_turn_notifies_while_the_window_is_in_the_background() {
        let mut n = Notifier::default();
        assert!(n.on_status(&status("RUNNING"), false).is_none());
        let notice = n.on_status(&status("NEEDS_REVIEW"), false).unwrap();
        assert_eq!(notice, Notice { source: Source::Session("s1".into()), summary: "Changes ready to review".into() });
        n.on_status(&status("RUNNING"), false);
        n.on_status(&status("AWAITING_USER"), false);
        let notice = n.on_status(&status("IDLE"), false).unwrap();
        assert_eq!(notice.summary, "The agent finished its turn");
    }

    #[test]
    fn only_the_end_of_a_turn_notifies() {
        let mut n = Notifier::default();
        // No turn seen yet (e.g. the app just started).
        assert!(n.on_status(&status("IDLE"), false).is_none());
        assert!(n.on_status(&status("NEEDS_REVIEW"), false).is_none(), "not after a turn");
        n.on_status(&status("RUNNING"), false);
        assert!(n.on_status(&status("ERROR"), false).is_none(), "errors notify as items");
        n.on_status(&status("RUNNING"), false);
        assert!(n.on_status(&status("NEEDS_REVIEW"), true).is_none(), "window focused");
        assert!(n.on_status(&json!({ "status": "IDLE" }), false).is_none(), "malformed");
    }

    #[test]
    fn a_newly_staged_session_notifies_for_its_repository_while_in_the_background() {
        let added = json!({ "repoId": "r1", "added": "Dark mode" });
        assert_eq!(
            on_staged(&added, false),
            Some(Notice { source: Source::Repository("r1".into()), summary: "Session staged: Dark mode".into() })
        );
        assert_eq!(on_staged(&added, true), None, "window focused");
        assert_eq!(on_staged(&json!({ "repoId": "r1", "added": null }), false), None, "updated or removed");
    }

    #[test]
    fn staged_sessions_and_open_items_both_count() {
        let store = Store::open_in_memory().unwrap();
        let repo = store.insert_repository("C:/r", "r", "main").unwrap();
        let pm = crate::pm::ensure_on(&store, &repo, "main").unwrap();
        assert_eq!(waiting_count(&store).unwrap(), 0);
        store
            .save_staged(&crate::staged::NewStaged {
                repo_id: &repo.id,
                task_id: None,
                title: "t",
                branch_name: "feat/t",
                first_message: "m",
            })
            .unwrap();
        assert_eq!(waiting_count(&store).unwrap(), 1);
        let item = attention::NewItem {
            kind: attention::kind::ERROR,
            summary: "e".into(),
            payload: Value::Null,
            request_id: None,
        };
        store.insert_attention(&pm.id, &item).unwrap();
        assert_eq!(waiting_count(&store).unwrap(), 2);
    }

    #[test]
    fn the_title_counts_what_is_waiting() {
        assert_eq!(window_title("Agent Studio", 0), "Agent Studio");
        assert_eq!(window_title("Agent Studio", 3), "(3) Agent Studio");
    }
}
