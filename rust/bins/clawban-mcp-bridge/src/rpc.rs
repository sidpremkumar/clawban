//! MCP over JSON-RPC 2.0, a message a line. What a client may send isn't known beforehand, so its JSON stays JSON.

use serde_json::{Map, Value, json};

use crate::app::{App, CALL, LIST, Request};
use crate::config::Env;

pub const VERSION: &str = "0.1.0";
const PROTOCOL: &str = "2025-06-18";

const INSTRUCTIONS: &str = "Clawban is the user's kanban app. Use these tools to plan work as boards and cards, link \
    Linear projects, start coding agents (T3 Code or Rex) on cards, and report progress. Include the clawban:// links \
    from tool results in replies so the user can open the board. Cards are handed to agents that see only the card, so \
    write every card's notes as a complete, explicit brief: Goal, Context, numbered Steps with exact files and \
    commands, Done when (checklist), Verify, Out of scope.";

/// JSON-RPC's own error codes.
#[derive(Clone, Copy, Debug)]
enum Code {
    Parse = -32700,
    InvalidRequest = -32600,
    NoSuchMethod = -32601,
    InvalidParams = -32602,
    Internal = -32603,
}

struct Refused(Code, String);

fn refusal(id: &Value, Refused(code, message): Refused) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code as i32, "message": message}})
}

/// Answers a client's messages.
pub struct Bridge<'a> {
    pub app: App<'a>,
    /// Where the agent runs, as the app wants to know it.
    pub context: Map<String, Value>,
}

/// What the environment says about where the agent runs.
pub fn context(env: &Env) -> Map<String, Value> {
    let said = [
        ("t3ThreadId", &env.thread),
        ("clawbanAgentId", &env.agent),
        ("rexBlockId", &env.block),
    ];
    let said = said
        .into_iter()
        .filter_map(|(key, value)| Some((key, value.as_ref()?)));
    said.filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| (key.to_owned(), value.as_str().into()))
        .collect()
}

impl Bridge<'_> {
    /// The answers to one line, none for a notification.
    pub fn answers(&mut self, line: &[u8]) -> Vec<Value> {
        let line = line.trim_ascii();
        if line.is_empty() {
            return Vec::new();
        }
        let refuse = |code, why: &str| vec![refusal(&Value::Null, Refused(code, why.to_owned()))];
        match serde_json::from_slice(line) {
            Err(_) => refuse(Code::Parse, "Parse error"),
            Ok(Value::Object(message)) => self.answer(&message).into_iter().collect(),
            Ok(Value::Array(batch)) if batch.iter().all(Value::is_object) => {
                let messages = batch.iter().filter_map(Value::as_object);
                messages
                    .filter_map(|message| self.answer(message))
                    .collect()
            }
            Ok(_) => refuse(Code::InvalidRequest, "Invalid Request"),
        }
    }

    fn answer(&mut self, message: &Map<String, Value>) -> Option<Value> {
        let id = message.get("id").filter(|id| !id.is_null())?;
        let method = message
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let params = message.get("params").unwrap_or(&Value::Null);
        Some(match self.run(method, params) {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(why) => refusal(id, why),
        })
    }

    fn run(&mut self, method: &str, params: &Value) -> Result<Value, Refused> {
        match method {
            "initialize" => {
                let asked = params["protocolVersion"].as_str().filter(|v| !v.is_empty());
                Ok(json!({
                    "protocolVersion": asked.unwrap_or(PROTOCOL),
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "clawban", "version": VERSION},
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => match self.app.ask(Request::Get("/tools", LIST)) {
                Ok(answer) => Ok(json!({"tools": answer.get("tools").unwrap_or(&json!([]))})),
                Err(why) => Err(Refused(Code::Internal, why.to_string())),
            },
            "tools/call" => {
                let missing = || "tools/call needs params.name".to_owned();
                let name = params["name"].as_str();
                let name = name.ok_or_else(|| Refused(Code::InvalidParams, missing()))?;
                Ok(self.call(name, &params["arguments"]))
            }
            _ => Err(Refused(
                Code::NoSuchMethod,
                format!("Method not found: {method}"),
            )),
        }
    }

    fn call(&mut self, name: &str, arguments: &Value) -> Value {
        let arguments = arguments.as_object().cloned().unwrap_or_default();
        let body = json!({"name": name, "arguments": arguments, "context": self.context});
        match self.app.ask(Request::Post("/call", &body, CALL)) {
            Ok(answer) => json!({
                "content": answer.get("content").unwrap_or(&json!([])),
                "isError": answer["isError"].as_bool().unwrap_or_default(),
            }),
            // As a tool's error the agent gets to read it, and can tell the user what to do.
            Err(why) => json!({
                "content": [{"type": "text", "text": why.to_string()}],
                "isError": true,
            }),
        }
    }
}
