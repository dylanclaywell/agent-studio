//! OS notifications for blocking attention items (design doc §5.1). Independent of
//! Tauri: `lib.rs` asks a `Notifier` whether an `attention-changed` event deserves a
//! notification, and shows it.

use std::collections::HashSet;

use serde_json::Value;

use crate::attention;

#[derive(Debug, PartialEq)]
pub struct Notice {
    pub session_id: String,
    pub summary: String,
}

/// Remembers which items have notified, so each notifies at most once.
#[derive(Default)]
pub struct Notifier {
    notified: HashSet<String>,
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
            session_id: item["sessionId"].as_str()?.into(),
            summary: item["summary"].as_str().unwrap_or("Needs your attention").into(),
        })
    }
}

/// The window title, with the number of open items when there are any.
pub fn window_title(base: &str, open_items: usize) -> String {
    if open_items == 0 {
        base.into()
    } else {
        format!("({open_items}) {base}")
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
        assert_eq!(notice, Notice { session_id: "s1".into(), summary: "PERMISSION a".into() });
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

    #[test]
    fn the_title_counts_open_items() {
        assert_eq!(window_title("Agent Studio", 0), "Agent Studio");
        assert_eq!(window_title("Agent Studio", 3), "(3) Agent Studio");
    }
}
