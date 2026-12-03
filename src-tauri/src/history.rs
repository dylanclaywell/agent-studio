//! Chat history: the session events a chat is rebuilt from, saved as they're sent so a
//! reopened app can show earlier conversation. Only complete messages are kept, not
//! streaming deltas; the frontend's chat reducer rebuilds the same items from them.
//! Turns taken outside the app (in a terminal) aren't recorded.

use serde_json::Value;

/// What the user sent; recorded by the session manager (the frontend shows its own copy
/// live).
pub const USER_MESSAGE: &str = "user-message";

/// Long strings (mostly tool output, e.g. a file read) are cut to this many characters.
const MAX_STRING_CHARS: usize = 20_000;

/// Whether an event sent to the frontend belongs in the history.
pub fn keep(name: &str, payload: &Value) -> bool {
    match name {
        USER_MESSAGE | "session-turn" | "session-problem" => true,
        "session-exited" => !payload["error"].is_null(),
        "session-stream" => {
            let event = &payload["event"];
            matches!(event["type"].as_str(), Some("assistant" | "user"))
                && event["parentToolUseId"].is_null()
        }
        _ => false,
    }
}

/// The payload as stored: without the session id (the row has it) and with long strings
/// shortened.
pub fn compact(payload: &Value) -> Value {
    let mut v = payload.clone();
    if let Some(obj) = v.as_object_mut() {
        obj.remove("sessionId");
    }
    shorten(&mut v);
    v
}

fn shorten(v: &mut Value) {
    match v {
        Value::String(s) if s.chars().count() > MAX_STRING_CHARS => {
            let cut: String = s.chars().take(MAX_STRING_CHARS).collect();
            *s = format!("{cut}\n… (shortened in saved history)");
        }
        Value::Array(items) => items.iter_mut().for_each(shorten),
        Value::Object(map) => map.values_mut().for_each(shorten),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_complete_top_level_messages_and_turn_endings() {
        let stream = |ty: &str, parent: Value| {
            json!({ "event": { "type": ty, "parentToolUseId": parent, "content": [] } })
        };
        assert!(keep("session-stream", &stream("assistant", Value::Null)));
        assert!(keep("session-stream", &stream("user", Value::Null)));
        assert!(!keep("session-stream", &stream("assistant", json!("toolu_1"))), "subagent");
        assert!(!keep("session-stream", &json!({ "event": { "type": "stream" } })), "delta");
        assert!(!keep("session-stream", &json!({ "event": { "type": "systemInit" } })));
        assert!(keep(USER_MESSAGE, &json!({ "text": "hi" })));
        assert!(keep("session-turn", &json!({})));
        assert!(keep("session-problem", &json!({ "message": "x" })));
        assert!(keep("session-exited", &json!({ "error": "crashed" })));
        assert!(!keep("session-exited", &json!({ "error": null })), "a normal stop");
        assert!(!keep("session-status", &json!({ "status": "IDLE" })));
        assert!(!keep("attention-changed", &json!({})));
    }

    #[test]
    fn compacting_drops_the_session_id_and_shortens_long_output() {
        let long = "é".repeat(MAX_STRING_CHARS + 5);
        let v = compact(&json!({
            "sessionId": "s1",
            "event": { "content": [{ "type": "toolResult", "content": long }] }
        }));
        assert!(v.get("sessionId").is_none());
        let out = v["event"]["content"][0]["content"].as_str().unwrap();
        assert!(out.starts_with(&"é".repeat(MAX_STRING_CHARS)));
        assert!(out.ends_with("(shortened in saved history)"));
        let short = compact(&json!({ "text": "hi" }));
        assert_eq!(short, json!({ "text": "hi" }));
    }
}
