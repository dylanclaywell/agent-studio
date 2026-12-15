//! Tools the app serves to an agent: a small MCP server over the hook server's port
//! (`hooks.rs` routes a session's requests here). Each POST carries one JSON-RPC message
//! and gets a plain JSON answer; there are no streams and no MCP session.
//!
//! Verified with CLI 2.1.347 (`tests/fixtures/mcp/requests.jsonl`): it first probes
//! `server/discover`, from a newer protocol, and falls back to `initialize` when that's
//! an unknown method.

use serde_json::{Value, json};

/// The server's name in the agent's MCP config, so its tools are `mcp__agent-studio__…`.
pub const SERVER_NAME: &str = "agent-studio";

/// The protocol versions this server's few messages are the same in, newest first.
const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Runs a tool with its arguments: the text for the agent, or what's wrong, for it to
/// correct and try again.
type Call = Box<dyn Fn(&Value) -> Result<String, String> + Send + Sync>;

pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    /// The JSON Schema of its arguments.
    pub input_schema: Value,
    pub call: Call,
}

/// The `--mcp-config` file's contents for the server at `url`.
pub fn config(url: &str) -> Value {
    json!({ "mcpServers": { SERVER_NAME: { "type": "http", "url": url } } })
}

/// The answer to a request's body, or `None` for a message that takes no answer (a
/// notification).
pub fn respond(tools: &[Tool], body: &str) -> Option<Value> {
    let Ok(message) = serde_json::from_str::<Value>(body) else {
        return Some(error(&Value::Null, PARSE_ERROR, "the request isn't JSON"));
    };
    if !message.is_object() {
        return Some(error(&Value::Null, INVALID_REQUEST, "expected one JSON-RPC message"));
    }
    let id = message.get("id").filter(|id| !id.is_null())?;
    // A response to a request of the server's, which sends none.
    let method = message.get("method").and_then(Value::as_str)?;
    let params = message.get("params").unwrap_or(&Value::Null);
    let result = match method {
        "initialize" => initialize(params),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools.iter().map(describe).collect::<Vec<_>>() }),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let Some(tool) = tools.iter().find(|t| t.name == name) else {
                return Some(error(id, INVALID_PARAMS, &format!("unknown tool: {name}")));
            };
            let (text, is_error) = match (tool.call)(params.get("arguments").unwrap_or(&Value::Null)) {
                Ok(text) => (text, false),
                Err(problem) => (problem, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
        }
        _ => return Some(error(id, METHOD_NOT_FOUND, &format!("unknown method: {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// The client's protocol version when this server knows it, else the newest it does.
fn initialize(params: &Value) -> Value {
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked.filter(|v| PROTOCOL_VERSIONS.contains(v)).unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
    })
}

fn describe(tool: &Tool) -> Value {
    json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.input_schema })
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What CLI 2.1.347 posted when it connected, listed the tools and called one.
    const RECORDED: &str = include_str!("../tests/fixtures/mcp/requests.jsonl");

    fn echo() -> Vec<Tool> {
        vec![Tool {
            name: "stage_session",
            description: "d",
            input_schema: json!({ "type": "object" }),
            call: Box::new(|args| match args["title"].as_str() {
                Some(title) => Ok(format!("got {title}")),
                None => Err("no title".into()),
            }),
        }]
    }

    fn ask(method: &str, params: Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": "a", "method": method, "params": params });
        respond(&echo(), &body.to_string()).unwrap()
    }

    #[test]
    fn the_recorded_exchange_is_answered() {
        let answers: Vec<Option<Value>> = RECORDED.lines().map(|l| respond(&echo(), l)).collect();
        let [discover, initialize, initialized, list, call] = &answers[..] else { panic!("{answers:?}") };
        let discover = discover.as_ref().unwrap();
        assert_eq!(discover["id"], "server-discover-probe-1");
        assert_eq!(discover["error"]["code"], METHOD_NOT_FOUND, "the CLI then falls back to initialize");
        let initialize = initialize.as_ref().unwrap();
        assert_eq!(initialize["id"], 0);
        assert_eq!(initialize["result"]["protocolVersion"], "2025-11-25");
        assert!(initialize["result"]["capabilities"]["tools"].is_object());
        assert_eq!(*initialized, None, "a notification takes no answer");
        let tool = &list.as_ref().unwrap()["result"]["tools"][0];
        assert_eq!((&tool["name"], &tool["inputSchema"]["type"]), (&json!("stage_session"), &json!("object")));
        let result = &call.as_ref().unwrap()["result"];
        assert_eq!(result["content"][0], json!({ "type": "text", "text": "got Dark mode" }));
        assert_eq!(result["isError"], false);
    }

    #[test]
    fn an_unknown_protocol_version_gets_the_newest_known() {
        let version = |v: &str| ask("initialize", json!({ "protocolVersion": v }))["result"]["protocolVersion"].clone();
        assert_eq!(version("2025-06-18"), "2025-06-18");
        assert_eq!(version("2099-01-01"), PROTOCOL_VERSIONS[0]);
    }

    #[test]
    fn a_tools_problem_is_a_result_and_a_bad_request_is_an_error() {
        let failed = ask("tools/call", json!({ "name": "stage_session" }));
        assert_eq!(failed["result"]["isError"], true);
        assert_eq!(failed["result"]["content"][0]["text"], "no title");
        assert_eq!(ask("tools/call", json!({ "name": "other" }))["error"]["code"], INVALID_PARAMS);
        assert_eq!(ask("resources/list", json!({}))["error"]["code"], METHOD_NOT_FOUND);
        assert_eq!(ask("ping", json!({}))["result"], json!({}));
        assert_eq!(respond(&echo(), "{").unwrap()["error"]["code"], PARSE_ERROR);
        assert_eq!(respond(&echo(), "[]").unwrap()["error"]["code"], INVALID_REQUEST);
    }
}
