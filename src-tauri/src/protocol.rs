//! The Claude Code CLI's stream-json protocol: parsing what the CLI prints on stdout,
//! and encoding what the app writes to its stdin.
//!
//! This is an interface the project doesn't own and it changes between CLI versions, so
//! parsing never fails. Each line becomes an [`Event`]; anything unrecognized becomes
//! [`Event::Unknown`] or [`Event::Malformed`], and [`ParsedLine::raw`] keeps the original
//! text for debugging. Unknown fields are ignored. Shapes come from the recorded
//! sessions in `tests/fixtures/cli/` (see `scripts/record-cli-fixtures.mjs`), not docs.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One line of CLI output, parsed, with the original text.
#[derive(Debug, Clone)]
pub struct ParsedLine {
    pub raw: String,
    pub event: Event,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    /// `system/init`, sent at the start of every turn.
    // Boxed: much larger than the other variants.
    SystemInit(Box<SystemInit>),
    /// `system/status`: `"requesting"` while waiting on the API, and the new
    /// `permission_mode` when the mode changes.
    Status {
        status: Option<String>,
        permission_mode: Option<String>,
    },
    /// A piece of the response as it streams (`--include-partial-messages`).
    Stream {
        parent_tool_use_id: Option<String>,
        event: StreamEvent,
    },
    /// A complete assistant message.
    Assistant(Message),
    /// A complete user message: tool results, or text such as an interrupt notice.
    User(Message),
    /// The CLI asks the host to allow a tool call. Must be answered, or the agent waits.
    PermissionRequest(PermissionRequest),
    /// Any other request from the CLI. It still expects a response.
    OtherControlRequest { request_id: String, subtype: String },
    /// The CLI's answer to a control request the app sent.
    ControlResponse(ControlResponse),
    /// The end of a turn.
    Result(TurnResult),
    /// Valid JSON of a type (or `type/subtype`) this parser doesn't handle.
    Unknown { kind: String },
    /// Not JSON, or a known type whose fields didn't have the expected types.
    Malformed { error: String },
}

/// A list field that reads as empty when the CLI sends something other than a list.
fn lenient_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Value>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Array(items) => items,
        _ => Vec::new(),
    })
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct SystemInit {
    pub session_id: String,
    #[serde(default)]
    pub cwd: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default, rename = "permissionMode")]
    pub permission_mode: Option<String>,
    #[serde(default)]
    pub claude_code_version: Option<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    // Shown in the Info tab. Kept as raw values (names, or objects with a `name`) so a
    // shape change in a CLI version can't make the whole init event malformed; anything
    // that isn't a list reads as empty.
    #[serde(default, deserialize_with = "lenient_list")]
    pub mcp_servers: Vec<Value>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub skills: Vec<Value>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub agents: Vec<Value>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub slash_commands: Vec<Value>,
    #[serde(default, deserialize_with = "lenient_list")]
    pub plugins: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum StreamEvent {
    MessageStart {
        message_id: Option<String>,
    },
    TextStart {
        index: u64,
    },
    ThinkingStart {
        index: u64,
    },
    ToolUseStart {
        index: u64,
        id: String,
        name: String,
    },
    TextDelta {
        index: u64,
        text: String,
    },
    ThinkingDelta {
        index: u64,
        thinking: String,
    },
    /// A piece of a tool call's input, as JSON text that is only complete at block stop.
    InputJsonDelta {
        index: u64,
        partial_json: String,
    },
    BlockStop {
        index: u64,
    },
    MessageStop,
    /// Other stream events (`message_delta`, `signature_delta`, new kinds).
    Other {
        kind: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub parent_tool_use_id: Option<String>,
    pub content: Vec<ContentBlock>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ContentBlock {
    Text {
        text: String,
    },
    Thinking {
        thinking: String,
    },
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    /// `content` is a string or an array of blocks, depending on the tool.
    ToolResult {
        tool_use_id: String,
        content: Value,
        is_error: bool,
    },
    Other {
        kind: String,
    },
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct PermissionRequest {
    #[serde(skip_deserializing)]
    pub request_id: String,
    pub tool_name: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub description: Option<String>,
    /// What "allow for this session" should apply. Destinations other than `session`
    /// must be rewritten first (see the design doc, §5.4).
    #[serde(default)]
    pub permission_suggestions: Vec<Value>,
    #[serde(default)]
    pub tool_use_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlResponse {
    pub request_id: String,
    /// `Ok(response body)` or `Err(error message)`.
    pub outcome: Result<Value, String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct TurnResult {
    /// `success`, `error_during_execution`, or others.
    pub subtype: String,
    #[serde(default)]
    pub is_error: bool,
    /// The final text. Absent when the turn was interrupted.
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub errors: Vec<String>,
    /// Running total for the whole CLI process, not this turn. Starts again from zero
    /// when the process restarts (including `--resume`).
    #[serde(default)]
    pub total_cost_usd: Option<f64>,
    #[serde(default)]
    pub permission_denials: Vec<PermissionDenial>,
    #[serde(default)]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct PermissionDenial {
    pub tool_name: String,
    #[serde(default)]
    pub tool_use_id: Option<String>,
    #[serde(default)]
    pub tool_input: Value,
}

/// Parses one line of CLI output. Never fails; see the module docs.
pub fn parse_line(line: &str) -> ParsedLine {
    let event = match serde_json::from_str::<Value>(line) {
        Ok(v) => parse_value(&v).unwrap_or_else(|error| Event::Malformed { error }),
        Err(e) => Event::Malformed {
            error: e.to_string(),
        },
    };
    ParsedLine {
        raw: line.to_string(),
        event,
    }
}

fn parse_value(v: &Value) -> Result<Event, String> {
    let ty = str_field(v, "type").unwrap_or_default();
    let subtype = str_field(v, "subtype");
    Ok(match (ty.as_str(), subtype.as_deref()) {
        ("system", Some("init")) => Event::SystemInit(Box::new(typed(v)?)),
        ("system", Some("status")) => Event::Status {
            status: str_field(v, "status"),
            permission_mode: str_field(v, "permissionMode"),
        },
        ("stream_event", _) => Event::Stream {
            parent_tool_use_id: str_field(v, "parent_tool_use_id"),
            event: parse_stream_event(v.get("event").unwrap_or(&Value::Null)),
        },
        ("assistant", _) => Event::Assistant(parse_message(v)),
        ("user", _) => Event::User(parse_message(v)),
        ("control_request", _) => parse_control_request(v)?,
        ("control_response", _) => Event::ControlResponse(parse_control_response(v)?),
        ("result", _) => Event::Result(typed(v)?),
        _ => Event::Unknown {
            kind: match subtype {
                Some(s) => format!("{ty}/{s}"),
                None => ty,
            },
        },
    })
}

fn parse_stream_event(e: &Value) -> StreamEvent {
    let index = e.get("index").and_then(Value::as_u64).unwrap_or(0);
    let kind = str_field(e, "type").unwrap_or_default();
    match kind.as_str() {
        "message_start" => StreamEvent::MessageStart {
            message_id: e.get("message").and_then(|m| str_field(m, "id")),
        },
        "content_block_start" => {
            let block = e.get("content_block").unwrap_or(&Value::Null);
            match str_field(block, "type").as_deref() {
                Some("text") => StreamEvent::TextStart { index },
                Some("thinking") => StreamEvent::ThinkingStart { index },
                Some("tool_use") => StreamEvent::ToolUseStart {
                    index,
                    id: str_field(block, "id").unwrap_or_default(),
                    name: str_field(block, "name").unwrap_or_default(),
                },
                other => StreamEvent::Other {
                    kind: format!("content_block_start/{}", other.unwrap_or("")),
                },
            }
        }
        "content_block_delta" => {
            let delta = e.get("delta").unwrap_or(&Value::Null);
            let text = |f| str_field(delta, f).unwrap_or_default();
            match str_field(delta, "type").as_deref() {
                Some("text_delta") => StreamEvent::TextDelta {
                    index,
                    text: text("text"),
                },
                Some("thinking_delta") => StreamEvent::ThinkingDelta {
                    index,
                    thinking: text("thinking"),
                },
                Some("input_json_delta") => StreamEvent::InputJsonDelta {
                    index,
                    partial_json: text("partial_json"),
                },
                other => StreamEvent::Other {
                    kind: format!("content_block_delta/{}", other.unwrap_or("")),
                },
            }
        }
        "content_block_stop" => StreamEvent::BlockStop { index },
        "message_stop" => StreamEvent::MessageStop,
        _ => StreamEvent::Other { kind },
    }
}

fn parse_message(v: &Value) -> Message {
    let content = match v.get("message").and_then(|m| m.get("content")) {
        // Messages the app sends (and their echoes) use a plain string.
        Some(Value::String(s)) => vec![ContentBlock::Text { text: s.clone() }],
        Some(Value::Array(blocks)) => blocks.iter().map(parse_block).collect(),
        _ => Vec::new(),
    };
    Message {
        parent_tool_use_id: str_field(v, "parent_tool_use_id"),
        content,
    }
}

fn parse_block(b: &Value) -> ContentBlock {
    let s = |f| str_field(b, f).unwrap_or_default();
    match str_field(b, "type").as_deref() {
        Some("text") => ContentBlock::Text { text: s("text") },
        Some("thinking") => ContentBlock::Thinking {
            thinking: s("thinking"),
        },
        Some("tool_use") => ContentBlock::ToolUse {
            id: s("id"),
            name: s("name"),
            input: b.get("input").cloned().unwrap_or(Value::Null),
        },
        Some("tool_result") => ContentBlock::ToolResult {
            tool_use_id: s("tool_use_id"),
            content: b.get("content").cloned().unwrap_or(Value::Null),
            is_error: b.get("is_error").and_then(Value::as_bool).unwrap_or(false),
        },
        other => ContentBlock::Other {
            kind: other.unwrap_or("").to_string(),
        },
    }
}

fn parse_control_request(v: &Value) -> Result<Event, String> {
    let request_id = str_field(v, "request_id").ok_or("control_request without request_id")?;
    let request = v.get("request").unwrap_or(&Value::Null);
    let subtype = str_field(request, "subtype").unwrap_or_default();
    if subtype == "can_use_tool" {
        let mut req: PermissionRequest = typed(request)?;
        req.request_id = request_id;
        Ok(Event::PermissionRequest(req))
    } else {
        Ok(Event::OtherControlRequest {
            request_id,
            subtype,
        })
    }
}

fn parse_control_response(v: &Value) -> Result<ControlResponse, String> {
    let r = v
        .get("response")
        .ok_or("control_response without response")?;
    let request_id = str_field(r, "request_id").ok_or("control_response without request_id")?;
    let outcome = if str_field(r, "subtype").as_deref() == Some("success") {
        Ok(r.get("response").cloned().unwrap_or(Value::Null))
    } else {
        Err(str_field(r, "error").unwrap_or_else(|| r.to_string()))
    };
    Ok(ControlResponse {
        request_id,
        outcome,
    })
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

fn typed<T: DeserializeOwned>(v: &Value) -> Result<T, String> {
    T::deserialize(v).map_err(|e| e.to_string())
}

// --- Messages the app sends -------------------------------------------------------

/// The startup handshake. The response lists commands, skills and models.
pub fn initialize(request_id: &str) -> String {
    control_request(request_id, json!({ "subtype": "initialize" }))
}

pub fn user_message(session_id: &str, text: &str) -> String {
    json!({
        "type": "user",
        "message": { "role": "user", "content": text },
        "parent_tool_use_id": null,
        "session_id": session_id,
    })
    .to_string()
}

/// Ends the current turn; the process keeps accepting messages.
pub fn interrupt(request_id: &str) -> String {
    control_request(request_id, json!({ "subtype": "interrupt" }))
}

/// `mode` is the CLI's name for it (`default`, `acceptEdits`, `auto`, ...).
pub fn set_permission_mode(request_id: &str, mode: &str) -> String {
    control_request(
        request_id,
        json!({ "subtype": "set_permission_mode", "mode": mode }),
    )
}

/// Allows a tool call. `updated_permissions` are applied by the CLI ("allow for this
/// session"); pass an empty slice to allow once.
pub fn allow(req: &PermissionRequest, updated_permissions: &[Value]) -> String {
    let mut body = json!({ "behavior": "allow", "updatedInput": req.input });
    if !updated_permissions.is_empty() {
        body["updatedPermissions"] = Value::from(updated_permissions.to_vec());
    }
    control_response(&req.request_id, body)
}

/// Answers an `AskUserQuestion` request: allows it with the input plus `answers`, a map
/// from each question's text to the chosen label (verified, design doc §9 item 14).
pub fn allow_with_answers(
    req: &PermissionRequest,
    answers: &std::collections::BTreeMap<String, String>,
) -> String {
    let mut input = match &req.input {
        Value::Object(o) => o.clone(),
        _ => serde_json::Map::new(),
    };
    input.insert("answers".into(), json!(answers));
    control_response(
        &req.request_id,
        json!({ "behavior": "allow", "updatedInput": input }),
    )
}

/// Denies a tool call. The agent sees `message` as the tool's error result.
pub fn deny(req: &PermissionRequest, message: &str) -> String {
    control_response(
        &req.request_id,
        json!({ "behavior": "deny", "message": message }),
    )
}

/// Refuses a control request the app doesn't handle, so the CLI isn't left waiting.
/// Mirrors the error shape the CLI itself uses; the CLI's handling of it is unverified.
pub fn error_response(request_id: &str, message: &str) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "error", "request_id": request_id, "error": message },
    })
    .to_string()
}

fn control_request(request_id: &str, request: Value) -> String {
    json!({ "type": "control_request", "request_id": request_id, "request": request }).to_string()
}

fn control_response(request_id: &str, response: Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": request_id, "response": response },
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    const SCENARIOS: &[&str] = &["basic", "permissions", "interrupt", "plan", "question", "resume"];

    fn fixture_lines(name: &str, stream: &str) -> Vec<String> {
        let path: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "tests",
            "fixtures",
            "cli",
            &format!("{name}.{stream}.jsonl"),
        ]
        .iter()
        .collect();
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect()
    }

    fn events(name: &str) -> Vec<Event> {
        fixture_lines(name, "stdout")
            .iter()
            .map(|l| parse_line(l).event)
            .collect()
    }

    fn results(evs: &[Event]) -> Vec<&TurnResult> {
        evs.iter()
            .filter_map(|e| match e {
                Event::Result(r) => Some(r),
                _ => None,
            })
            .collect()
    }

    fn permission_requests(evs: &[Event]) -> Vec<&PermissionRequest> {
        evs.iter()
            .filter_map(|e| match e {
                Event::PermissionRequest(r) => Some(r),
                _ => None,
            })
            .collect()
    }

    /// Every recorded line parses, and the only unhandled kinds are the known ones.
    /// When re-recorded fixtures add a kind, this fails so it gets looked at.
    #[test]
    fn every_fixture_line_parses() {
        let mut unknown = BTreeSet::new();
        for name in SCENARIOS {
            for line in fixture_lines(name, "stdout") {
                match parse_line(&line).event {
                    Event::Malformed { error } => panic!("{name}: {error}\n{line}"),
                    Event::Unknown { kind } => {
                        unknown.insert(kind);
                    }
                    _ => {}
                }
            }
        }
        let expected: BTreeSet<String> = ["rate_limit_event", "system/thinking_tokens"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(unknown, expected);
    }

    #[test]
    fn basic_turn() {
        let evs = events("basic");
        let Event::ControlResponse(init) = &evs[0] else {
            panic!(
                "first event should be the initialize response: {:?}",
                evs[0]
            );
        };
        assert_eq!(init.request_id, "init-1");
        assert!(init.outcome.as_ref().unwrap()["commands"].is_array());

        let si = evs
            .iter()
            .find_map(|e| match e {
                Event::SystemInit(s) => Some(s),
                _ => None,
            })
            .unwrap();
        assert_eq!(si.permission_mode.as_deref(), Some("default"));
        assert!(si.claude_code_version.is_some());
        assert!(si.tools.iter().any(|t| t == "Write"));

        let streamed: String = evs
            .iter()
            .filter_map(|e| match e {
                Event::Stream {
                    event: StreamEvent::TextDelta { text, .. },
                    ..
                } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(streamed, "pineapple");

        let r = results(&evs);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].subtype, "success");
        assert_eq!(r[0].result.as_deref(), Some("pineapple"));
        assert!(r[0].total_cost_usd.unwrap() > 0.0);
    }

    #[test]
    fn permission_allow_for_session_and_deny() {
        let evs = events("permissions");
        let reqs = permission_requests(&evs);
        // The second Write didn't prompt: the first allow applied acceptEdits.
        let tools: Vec<&str> = reqs.iter().map(|r| r.tool_name.as_str()).collect();
        assert_eq!(tools, ["Write", "Bash"]);
        assert_eq!(reqs[0].permission_suggestions[0]["mode"], "acceptEdits");
        assert_eq!(reqs[1].input["command"], "git add a.txt");
        assert_eq!(
            reqs[1].permission_suggestions[0]["destination"],
            "localSettings"
        );

        assert!(evs.iter().any(|e| matches!(
            e,
            Event::Status { permission_mode: Some(m), .. } if m == "acceptEdits"
        )));

        let denied_result = evs.iter().find_map(|e| match e {
            Event::User(m) => m.content.iter().find_map(|b| match b {
                ContentBlock::ToolResult {
                    is_error: true,
                    content,
                    ..
                } => Some(content.clone()),
                _ => None,
            }),
            _ => None,
        });
        assert!(
            denied_result
                .unwrap()
                .as_str()
                .unwrap()
                .starts_with("Not now")
        );

        let r = results(&evs);
        assert_eq!(r.len(), 3);
        assert_eq!(r[2].permission_denials[0].tool_name, "Bash");
        // The cost is a running total for the process.
        let costs: Vec<f64> = r.iter().map(|r| r.total_cost_usd.unwrap()).collect();
        assert!(costs.windows(2).all(|w| w[1] > w[0]), "{costs:?}");
    }

    #[test]
    fn interrupted_turn() {
        let evs = events("interrupt");
        assert!(evs.iter().any(|e| matches!(
            e,
            Event::ControlResponse(ControlResponse { request_id, outcome: Ok(_) }) if request_id == "int-1"
        )));
        let r = results(&evs);
        assert_eq!(r[0].subtype, "error_during_execution");
        assert!(r[0].is_error);
        assert_eq!(r[0].result, None);
        assert!(!r[0].errors.is_empty());
        assert_eq!(r[1].result.as_deref(), Some("still-here"));
    }

    #[test]
    fn a_question_is_a_permission_request_answered_with_answers() {
        let evs = events("question");
        let reqs = permission_requests(&evs);
        assert_eq!(reqs.len(), 1);
        assert_eq!(reqs[0].tool_name, "AskUserQuestion");
        let q = &reqs[0].input["questions"][0];
        assert!(q["question"].is_string() && q["options"].as_array().is_some_and(|o| o.len() == 3));

        // The recorded answer: allow, with the questions plus an `answers` map.
        let sent = fixture_lines("question", "stdin");
        let answer: Value = sent
            .iter()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .find(|v| v["type"] == "control_response")
            .unwrap();
        let body = &answer["response"]["response"];
        assert_eq!(body["behavior"], "allow");
        let chosen = body["updatedInput"]["answers"][q["question"].as_str().unwrap()]
            .as_str()
            .unwrap()
            .to_string();
        let answers = [(q["question"].as_str().unwrap().to_string(), chosen.clone())].into();
        assert_eq!(
            serde_json::from_str::<Value>(&allow_with_answers(reqs[0], &answers)).unwrap(),
            answer,
            "the builder sends what was verified"
        );
        let results: Vec<_> = evs
            .iter()
            .filter_map(|e| match e {
                Event::Result(r) => r.result.clone(),
                _ => None,
            })
            .collect();
        assert_eq!(results, [format!("You chose {chosen}.")]);
    }

    #[test]
    fn plan_approval_is_a_permission_request() {
        let evs = events("plan");
        let reqs = permission_requests(&evs);
        let plan = reqs.iter().find(|r| r.tool_name == "ExitPlanMode").unwrap();
        assert!(!plan.input["plan"].as_str().unwrap().is_empty());
        assert!(evs.iter().any(|e| matches!(
            e,
            Event::ControlResponse(ControlResponse { request_id, outcome: Ok(_) }) if request_id == "mode-1"
        )));
    }

    #[test]
    fn tool_use_streams_its_input() {
        let evs = events("permissions");
        let start = evs.iter().find_map(|e| match e {
            Event::Stream {
                event: StreamEvent::ToolUseStart { index, name, .. },
                ..
            } => Some((*index, name.clone())),
            _ => None,
        });
        let (index, name) = start.unwrap();
        assert_eq!(name, "Write");
        let json: String = evs
            .iter()
            .skip_while(|e| {
                !matches!(e, Event::Stream { event: StreamEvent::ToolUseStart { .. }, .. })
            })
            .take_while(|e| !matches!(e, Event::Stream { event: StreamEvent::BlockStop { index: i }, .. } if *i == index))
            .filter_map(|e| match e {
                Event::Stream {
                    event: StreamEvent::InputJsonDelta { partial_json, .. },
                    ..
                } => Some(partial_json.as_str()),
                _ => None,
            })
            .collect();
        let input: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(input["content"], "a");
    }

    #[test]
    fn unexpected_input_is_never_fatal() {
        let p = parse_line("not json");
        assert!(matches!(p.event, Event::Malformed { .. }));
        assert_eq!(p.raw, "not json");

        assert_eq!(
            parse_line(r#"{"type":"brand_new","x":1}"#).event,
            Event::Unknown {
                kind: "brand_new".into()
            }
        );
        assert_eq!(
            parse_line(r#"{"type":"system","subtype":"new_thing"}"#).event,
            Event::Unknown {
                kind: "system/new_thing".into()
            }
        );
        // A known type with a wrongly typed field is malformed, not a panic.
        assert!(matches!(
            parse_line(r#"{"type":"result","subtype":"success","total_cost_usd":"lots"}"#).event,
            Event::Malformed { .. }
        ));
        // Unknown fields and missing optional ones are fine.
        assert!(matches!(
            parse_line(r#"{"type":"result","subtype":"success","brand_new_field":true}"#).event,
            Event::Result(_)
        ));
        assert_eq!(
            parse_line(
                r#"{"type":"control_request","request_id":"r1","request":{"subtype":"mystery"}}"#
            )
            .event,
            Event::OtherControlRequest {
                request_id: "r1".into(),
                subtype: "mystery".into()
            }
        );
    }

    /// The recordings are committed, so they must not carry the identity of whoever
    /// recorded them: checked against this machine's user name, and for any email
    /// address but the placeholders. Streamed tool input is joined first, because its
    /// pieces can split a name in two (which an earlier version of the script missed).
    #[test]
    fn fixtures_contain_no_personal_data() {
        let user = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default()
            .to_lowercase();
        let allowed_emails = ["fixture@example.com"];
        for name in SCENARIOS {
            for stream in ["stdout", "stdin"] {
                let lines = fixture_lines(name, stream);
                let mut text = lines.join("\n");
                for line in &lines {
                    let v: Value = serde_json::from_str(line).unwrap_or(Value::Null);
                    if let Some(piece) = v["event"]["delta"]["partial_json"].as_str() {
                        text.push_str(piece);
                    }
                }
                let lower = text.to_lowercase();
                if user.len() >= 3 {
                    assert!(
                        !lower.contains(&user),
                        "{name}.{stream} contains the user name"
                    );
                }
                for email in emails(&text) {
                    assert!(
                        allowed_emails.contains(&email.as_str()),
                        "{name}.{stream} contains an email address"
                    );
                }
            }
        }
    }

    /// Rough email finder: `local@domain.tld` around each `@`.
    fn emails(text: &str) -> Vec<String> {
        let local = |c: char| c.is_ascii_alphanumeric() || "._%+-".contains(c);
        let domain = |c: char| c.is_ascii_alphanumeric() || ".-".contains(c);
        let mut out = Vec::new();
        for (at, _) in text.match_indices('@') {
            let before: String = text[..at]
                .chars()
                .rev()
                .take_while(|c| local(*c))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let after: String = text[at + 1..].chars().take_while(|c| domain(*c)).collect();
            if !before.is_empty() && after.contains('.') {
                out.push(format!("{before}@{after}"));
            }
        }
        out
    }

    #[test]
    fn email_finder() {
        assert_eq!(emails("x a.b@c.org y"), ["a.b@c.org"]);
        assert!(emails("<EMAIL> and @handle and a@b").is_empty());
    }

    /// What the app sends matches what the recording script sent to the real CLI.
    #[test]
    fn outgoing_messages_match_recorded_input() {
        let parse = |s: &str| serde_json::from_str::<Value>(s).unwrap();
        let sent = fixture_lines("interrupt", "stdin");
        let session_id = parse(&sent[1])["session_id"].as_str().unwrap().to_string();
        assert_eq!(parse(&initialize("init-1")), parse(&sent[0]));
        assert_eq!(
            parse(&user_message(
                &session_id,
                "Write a 600-word story about a lighthouse. Do not use any tools."
            )),
            parse(&sent[1])
        );
        assert_eq!(parse(&interrupt("int-1")), parse(&sent[2]));

        let evs = events("permissions");
        let reqs = permission_requests(&evs);
        let sent = fixture_lines("permissions", "stdin");
        let recorded = |id: &str| {
            sent.iter()
                .map(|l| parse(l))
                .find(|v| v["response"]["request_id"] == id)
                .unwrap()
        };
        assert_eq!(
            parse(&allow(reqs[0], &reqs[0].permission_suggestions)),
            recorded(&reqs[0].request_id)
        );
        assert_eq!(
            parse(&deny(reqs[1], "Not now. Tell me you were denied and stop.")),
            recorded(&reqs[1].request_id)
        );

        let sent = fixture_lines("plan", "stdin");
        let mode = sent
            .iter()
            .map(|l| parse(l))
            .find(|v| v["request_id"] == "mode-1");
        assert_eq!(
            parse(&set_permission_mode("mode-1", "acceptEdits")),
            mode.unwrap()
        );
    }
}

/// The JSON the frontend receives (src/chat/events.ts mirrors it). Field names and
/// tags here are a contract with the TypeScript side.
#[cfg(test)]
mod frontend_shape {
    use super::*;

    fn json(line: &str) -> Value {
        serde_json::to_value(parse_line(line).event).unwrap()
    }

    #[test]
    fn stream_and_message_events() {
        let v = json(
            r#"{"type":"stream_event","parent_tool_use_id":null,"event":{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"hi"}}}"#,
        );
        assert_eq!(
            v,
            json!({"type":"stream","parentToolUseId":null,"event":{"type":"textDelta","index":1,"text":"hi"}})
        );

        let v = json(
            r#"{"type":"stream_event","event":{"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"t1","name":"Bash"}}}"#,
        );
        assert_eq!(
            v["event"],
            json!({"type":"toolUseStart","index":0,"id":"t1","name":"Bash"})
        );

        let v = json(
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok","is_error":true}]}}"#,
        );
        assert_eq!(
            v,
            json!({"type":"user","parentToolUseId":null,"content":[{"type":"toolResult","toolUseId":"t1","content":"ok","isError":true}]})
        );

        let v = json(
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
        );
        assert_eq!(
            v["content"][0],
            json!({"type":"toolUse","id":"t1","name":"Bash","input":{"command":"ls"}})
        );
    }

    #[test]
    fn permission_result_and_status_events() {
        let v = json(
            r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{},"tool_use_id":"t1"}}"#,
        );
        assert_eq!(v["type"], "permissionRequest");
        assert_eq!(v["requestId"], "r1");
        assert_eq!(v["toolName"], "Bash");
        assert_eq!(v["toolUseId"], "t1");

        let v = json(
            r#"{"type":"result","subtype":"success","result":"done","total_cost_usd":0.5,"is_error":false}"#,
        );
        assert_eq!(v["type"], "result");
        assert_eq!(v["totalCostUsd"], 0.5);
        assert_eq!(v["isError"], false);

        let v = json(
            r#"{"type":"system","subtype":"status","status":"requesting","permissionMode":"auto"}"#,
        );
        assert_eq!(
            v,
            json!({"type":"status","status":"requesting","permissionMode":"auto"})
        );

        let v = json(
            r#"{"type":"system","subtype":"init","session_id":"s","model":"m","claude_code_version":"2"}"#,
        );
        assert_eq!(v["type"], "systemInit");
        assert_eq!(v["claudeCodeVersion"], "2");
        assert_eq!(v["mcpServers"], json!([]));

        let v = json(
            r#"{"type":"system","subtype":"init","session_id":"s","mcp_servers":[{"name":"db","status":"failed"}],"skills":["a"],"agents":[{"name":"x"}],"plugins":"not a list"}"#,
        );
        assert_eq!(v["type"], "systemInit", "{v}");
        assert_eq!(v["plugins"], json!([]), "a list field that isn't a list reads as empty");
        let v = json(
            r#"{"type":"system","subtype":"init","session_id":"s","mcp_servers":[{"name":"db","status":"failed"}],"skills":["a"],"agents":[{"name":"x"}]}"#,
        );
        assert_eq!(v["mcpServers"][0]["status"], "failed");
        assert_eq!(v["skills"], json!(["a"]));
        assert_eq!(v["agents"][0]["name"], "x");
    }
}
