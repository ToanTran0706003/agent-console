use crate::{model::AgentKind, CoreError, Result};
use serde_json::{json, Value};

use super::wait::{ANSWER_MAX, WAIT_CAP};

pub const SERVER_NAME: &str = "ac_team";

/// Synchronous operations, run by the HTTP layer on `spawn_blocking`.
pub trait TeamOps: Send + Sync {
    fn create_worker(&self, lead_id: &str, a: CreateWorkerArgs) -> Result<Value>;
    fn send(&self, lead_id: &str, worker: &str, text: &str) -> Result<Value>;
    fn wait(&self, lead_id: &str, worker: &str, timeout_s: u64) -> Result<Value>;
    fn status(&self, lead_id: &str) -> Result<Value>;
    fn stop(&self, lead_id: &str, worker: &str) -> Result<Value>;
    fn wait_cap_s(&self) -> u64 {
        WAIT_CAP.as_secs()
    }
}

pub struct CreateWorkerArgs {
    pub title: String,
    pub agent: AgentKind,
    pub task: String,
    pub edit: bool,
}

/// `None` = notification (HTTP 202, empty body).
pub fn handle(ops: &dyn TeamOps, lead_id: &str, body: &[u8]) -> Option<Vec<u8>> {
    let request: Value = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(_) => return encode(rpc_error(Value::Null, -32700, "parse error")),
    };
    let Some(object) = request.as_object() else {
        return encode(rpc_error(Value::Null, -32600, "invalid request"));
    };
    let method = match object.get("method").and_then(Value::as_str) {
        Some(method) if object.get("jsonrpc") == Some(&json!("2.0")) => method,
        _ => return encode(rpc_error(Value::Null, -32600, "invalid request")),
    };
    if method.starts_with("notifications/") {
        return None;
    }
    let id = object.get("id")?;
    if !id.is_null() && !id.is_string() && !id.is_number() {
        return encode(rpc_error(Value::Null, -32600, "invalid request id"));
    }
    let result = match method {
        "initialize" => {
            let supported = ["2025-06-18", "2025-03-26", "2024-11-05"];
            let version = request["params"]["protocolVersion"]
                .as_str()
                .filter(|version| supported.contains(version))
                .unwrap_or(supported[0]);
            json!({"protocolVersion":version, "capabilities":{"tools":{}},
                "serverInfo":{"name":SERVER_NAME, "version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => tool_list(ops.wait_cap_s()),
        "tools/call" => {
            let params = &request["params"];
            match call_tool(ops, lead_id, params) {
                Ok(value) => tool_result(value.to_string(), false),
                Err(error) => {
                    let text = error.to_string();
                    let text = if params["name"] == "team_wait" {
                        text.chars().take(ANSWER_MAX).collect()
                    } else {
                        text
                    };
                    tool_result(text, true)
                }
            }
        }
        _ => return encode(rpc_error(id.clone(), -32601, "method not found")),
    };
    encode(json!({"jsonrpc":"2.0", "id":id, "result":result}))
}

fn encode(value: Value) -> Option<Vec<u8>> {
    serde_json::to_vec(&value).ok()
}

fn rpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id":id, "error":{"code":code, "message":message}})
}

fn tool_result(text: String, is_error: bool) -> Value {
    json!({"content":[{"type":"text", "text":text}], "isError":is_error})
}

fn invalid(message: impl Into<String>) -> CoreError {
    CoreError::Invalid(message.into())
}

fn string_arg<'a>(args: &'a Value, name: &str, max: Option<usize>) -> Result<&'a str> {
    let text = args[name]
        .as_str()
        .ok_or_else(|| invalid(format!("{name} must be a string")))?;
    if let Some(max) = max {
        if text.chars().count() > max {
            return Err(invalid(format!("{name} must be at most {max} characters")));
        }
    }
    Ok(text)
}

fn worker_arg(args: &Value, allow_any: bool) -> Result<&str> {
    let worker = string_arg(args, "worker", None)?;
    if allow_any && worker == "any" {
        return Ok(worker);
    }
    if let Some(number) = worker.strip_prefix('w') {
        if number.starts_with(|c: char| ('1'..='9').contains(&c))
            && number.bytes().all(|c| c.is_ascii_digit())
        {
            return Ok(worker);
        }
    }
    Err(invalid(if allow_any {
        "worker must be w<n> (n >= 1) or any"
    } else {
        "worker must be w<n> (n >= 1)"
    }))
}

fn timeout_arg(args: &Value, cap: u64) -> Result<u64> {
    match args.get("timeout_s") {
        None => Ok(cap),
        Some(value) => {
            if let Some(seconds) = value.as_u64() {
                Ok(seconds.clamp(1, cap))
            } else if let Some(seconds) = value.as_i64() {
                Ok(seconds.max(1) as u64)
            } else {
                Err(invalid("timeout_s must be an integer"))
            }
        }
    }
}

fn call_tool(ops: &dyn TeamOps, lead_id: &str, params: &Value) -> Result<Value> {
    if !params.is_object() {
        return Err(invalid("tools/call params must be an object"));
    }
    let name = string_arg(params, "name", None)?;
    let empty = json!({});
    let args = params.get("arguments").unwrap_or(&empty);
    if !args.is_object() {
        return Err(invalid("tool arguments must be an object"));
    }
    match name {
        "team_create_worker" => {
            let title = string_arg(args, "title", Some(60))?;
            let agent = match args["agent"].as_str() {
                Some("claude") => AgentKind::Claude,
                Some("codex") => AgentKind::Codex,
                _ => return Err(invalid("agent must be claude or codex")),
            };
            let task = string_arg(args, "task", Some(20000))?;
            let edit = args["edit"]
                .as_bool()
                .ok_or_else(|| invalid("edit must be a boolean"))?;
            ops.create_worker(
                lead_id,
                CreateWorkerArgs {
                    title: title.into(),
                    agent,
                    task: task.into(),
                    edit,
                },
            )
        }
        "team_send" => ops.send(
            lead_id,
            worker_arg(args, false)?,
            string_arg(args, "text", Some(20000))?,
        ),
        "team_wait" => ops.wait(
            lead_id,
            worker_arg(args, true)?,
            timeout_arg(args, ops.wait_cap_s())?,
        ),
        "team_status" => ops.status(lead_id),
        "team_stop" => ops.stop(lead_id, worker_arg(args, false)?),
        _ => Err(invalid(format!("unknown tool: {name}"))),
    }
}

fn tool_list(cap: u64) -> Value {
    let worker = json!({"type":"string", "pattern":"^w[1-9][0-9]*$",
        "description":"Worker handle returned by team_create_worker, such as w1."});
    json!({"tools":[
        {"name":"team_create_worker",
         "description":"team_create_worker starts a Claude or Codex worker for a task. The app chooses its worktree, branch and permissions; creation may wait for user approval or capacity. Use team_wait to await progress.",
         "inputSchema":{"type":"object", "properties":{
             "title":{"type":"string", "maxLength":60},
             "agent":{"type":"string", "enum":["claude","codex"]},
             "task":{"type":"string", "maxLength":20000},
             "edit":{"type":"boolean"}}, "required":["title","agent","task","edit"]}},
        {"name":"team_send",
         "description":"team_send sends a message or follow-up task to one worker in your team.",
         "inputSchema":{"type":"object", "properties":{
             "worker":worker, "text":{"type":"string", "maxLength":20000}},
             "required":["worker","text"]}},
        {"name":"team_wait",
         "description":format!("team_wait waits for one worker, or any worker, to finish or need attention, for at most {cap} seconds. A worker report contains worker, state, turn_ok, summary (last agent text), files_changed, tokens (for the turn) and needs (the pending permission or question). The answer is at most {ANSWER_MAX} characters. Call team_wait again if workers are still running."),
         "inputSchema":{"type":"object", "properties":{
             "worker":{"type":"string", "pattern":"^(w[1-9][0-9]*|any)$",
                 "description":"Worker handle such as w1, or any for the first worker needing attention."},
             "timeout_s":{"type":"integer", "minimum":1, "maximum":cap, "default":cap}},
             "required":["worker"]}},
        {"name":"team_status",
         "description":"team_status reports the status of all workers in your team, including queued workers.",
         "inputSchema":{"type":"object", "properties":{}}},
        {"name":"team_stop",
         "description":"team_stop stops one worker in your team and preserves its history.",
         "inputSchema":{"type":"object", "properties":{"worker":worker}, "required":["worker"]}}
    ]})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CoreError;
    use serde_json::json;

    // S-TEAM-5
    #[test]
    fn wait_cap_matches_description() {
        let ops = FakeOps::default();
        let seconds = WAIT_CAP.as_secs();
        assert_eq!(seconds, 600, "recorded client timeouts support ten minutes");
        let tools = reply(
            &ops,
            json!({"jsonrpc":"2.0", "id":1, "method":"tools/list"}),
        );
        let tool = tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == "team_wait")
            .unwrap();
        let description = tool["description"].as_str().unwrap();
        assert!(description.contains(&format!("at most {seconds} seconds")));
        assert_eq!(
            tool["inputSchema"]["properties"]["timeout_s"]["maximum"],
            seconds
        );
        assert_eq!(
            timeout_arg(&json!({"timeout_s":u64::MAX}), seconds).unwrap(),
            seconds
        );
        assert_eq!(timeout_arg(&json!({"timeout_s":0}), seconds).unwrap(), 1);
        assert!(
            description.contains("8000 characters") && description.contains("files_changed"),
            "team_wait must advertise the structured report and response cap"
        );
    }
    use std::sync::Mutex;

    #[derive(Default)]
    struct FakeOps {
        calls: Mutex<Vec<Value>>,
        fail: bool,
    }

    impl FakeOps {
        fn record(&self, call: Value) -> Result<Value> {
            self.calls.lock().unwrap().push(call.clone());
            if self.fail {
                Err(CoreError::Invalid("worker unavailable".into()))
            } else {
                Ok(call)
            }
        }
    }

    impl TeamOps for FakeOps {
        fn create_worker(&self, lead_id: &str, a: CreateWorkerArgs) -> Result<Value> {
            self.record(json!({"op":"create", "lead":lead_id, "title":a.title,
                "agent":a.agent, "task":a.task, "edit":a.edit}))
        }
        fn send(&self, lead_id: &str, worker: &str, text: &str) -> Result<Value> {
            self.record(json!({"op":"send", "lead":lead_id, "worker":worker, "text":text}))
        }
        fn wait(&self, lead_id: &str, worker: &str, timeout_s: u64) -> Result<Value> {
            self.record(
                json!({"op":"wait", "lead":lead_id, "worker":worker, "timeout_s":timeout_s}),
            )
        }
        fn status(&self, lead_id: &str) -> Result<Value> {
            self.record(json!({"op":"status", "lead":lead_id}))
        }
        fn stop(&self, lead_id: &str, worker: &str) -> Result<Value> {
            self.record(json!({"op":"stop", "lead":lead_id, "worker":worker}))
        }
    }

    fn reply(ops: &FakeOps, request: Value) -> Value {
        serde_json::from_slice(
            &handle(ops, "lead-1", &serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap()
    }

    fn call(ops: &FakeOps, name: &str, arguments: Value) -> Value {
        reply(
            ops,
            json!({"jsonrpc":"2.0", "id":7, "method":"tools/call",
            "params":{"name":name, "arguments":arguments}}),
        )
    }

    fn fixture_request(fixture: &str, method: &str) -> Value {
        fixture
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|body| body["method"] == method)
            .unwrap()
    }

    #[test]
    fn initialize_list_call_round_trip() {
        for fixture in [
            include_str!("../../../../fixtures/protocol/team-mcp-claude.http.txt"),
            include_str!("../../../../fixtures/protocol/team-mcp-codex.http.txt"),
        ] {
            let ops = FakeOps::default();
            let init = fixture_request(fixture, "initialize");
            let response = reply(&ops, init.clone());
            assert_eq!(response["id"], init["id"]);
            assert_eq!(
                response["result"],
                json!({"protocolVersion":"2025-06-18",
                "capabilities":{"tools":{}}, "serverInfo":{"name":"ac_team", "version":env!("CARGO_PKG_VERSION")}})
            );
            let listed = reply(&ops, fixture_request(fixture, "tools/list"));
            let names: Vec<_> = listed["result"]["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|tool| tool["name"].as_str().unwrap())
                .collect();
            assert_eq!(
                names,
                [
                    "team_create_worker",
                    "team_send",
                    "team_wait",
                    "team_status",
                    "team_stop"
                ]
            );
            let request = fixture_request(fixture, "tools/call");
            let response = reply(&ops, request.clone());
            assert_eq!(response["id"], request["id"]);
            assert_eq!(response["result"]["isError"], false);
            assert_eq!(response["result"]["content"][0]["type"], "text");
            let text = response["result"]["content"][0]["text"].as_str().unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(text).unwrap(),
                json!({"op":"wait", "lead":"lead-1", "worker":"w1", "timeout_s":5})
            );
            assert!(!text.contains('\n'));
            assert_eq!(ops.calls.lock().unwrap().len(), 1);
        }
    }

    #[test]
    fn discover_is_method_not_found() {
        let request = fixture_request(
            include_str!("../../../../fixtures/protocol/team-mcp-claude.http.txt"),
            "server/discover",
        );
        let response = reply(&FakeOps::default(), request.clone());
        assert_eq!(response["id"], request["id"]);
        assert_eq!(response["error"]["code"], -32601);
        let unknown = reply(
            &FakeOps::default(),
            json!({"jsonrpc":"2.0", "id":3, "method":"resources/list"}),
        );
        assert_eq!(unknown["error"]["code"], -32601);
    }

    /// The body of every request in a recording, as the client sent it. Responses have no `method`.
    fn fixture_bodies(fixture: &str) -> Vec<&str> {
        fixture
            .lines()
            .filter(|line| {
                serde_json::from_str::<Value>(line).is_ok_and(|body| body.get("method").is_some())
            })
            .collect()
    }

    #[test]
    fn replays_every_fixture_request() {
        const SUPPORTED: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
        for (client, fixture) in [
            (
                "claude",
                include_str!("../../../../fixtures/protocol/team-mcp-claude.http.txt"),
            ),
            (
                "codex",
                include_str!("../../../../fixtures/protocol/team-mcp-codex.http.txt"),
            ),
        ] {
            let bodies = fixture_bodies(fixture);
            assert!(!bodies.is_empty(), "{client}: no request found");
            // every POST of a recording carries exactly one such body
            let posts = fixture.lines().filter(|l| l.starts_with("POST ")).count();
            assert_eq!(bodies.len(), posts, "{client}");
            let ops = FakeOps::default();
            let mut tool_calls = 0;
            for body in bodies {
                let request: Value = serde_json::from_str(body).unwrap();
                let method = request["method"].as_str().unwrap();
                let answer = handle(&ops, "lead-1", body.as_bytes());
                if method.starts_with("notifications/") {
                    assert!(answer.is_none(), "{client} {method}");
                    continue;
                }
                let answer = answer.unwrap_or_else(|| panic!("{client} {method}: no reply"));
                let response: Value = serde_json::from_slice(&answer).unwrap();
                assert!(
                    request["id"].is_string() || request["id"].is_number(),
                    "{client} {method}: the recording has no usable id"
                );
                assert_eq!(response["jsonrpc"], "2.0", "{client} {method}");
                assert_eq!(response["id"], request["id"], "{client} {method}");
                match method {
                    "initialize" => {
                        let version = response["result"]["protocolVersion"].as_str().unwrap();
                        assert!(SUPPORTED.contains(&version), "{client}: {version}");
                    }
                    "tools/list" => {
                        let tools = response["result"]["tools"].as_array().unwrap();
                        assert_eq!(tools.len(), 5, "{client}");
                    }
                    "tools/call" => {
                        tool_calls += 1;
                        assert!(response.get("error").is_none(), "{client}: {response}");
                        assert_eq!(response["result"]["isError"], false, "{client}");
                        let sent = &request["params"]["arguments"];
                        assert_eq!(
                            *ops.calls.lock().unwrap().last().unwrap(),
                            json!({"op":"wait", "lead":"lead-1", "worker":sent["worker"],
                                "timeout_s":sent["timeout_s"].as_u64().unwrap().clamp(1, 600)}),
                            "{client}"
                        );
                    }
                    _ => assert_eq!(response["error"]["code"], -32601, "{client} {method}"),
                }
            }
            // only tools/call reaches the operations
            assert_eq!(ops.calls.lock().unwrap().len(), tool_calls, "{client}");
        }
    }

    #[test]
    fn notification_has_no_body() {
        let ops = FakeOps::default();
        for request in [
            json!({"jsonrpc":"2.0", "method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0", "id":4, "method":"notifications/cancelled"}),
            json!({"jsonrpc":"2.0", "method":"tools/call", "params":{"name":"team_stop", "arguments":{"worker":"w1"}}}),
        ] {
            assert!(handle(&ops, "lead-1", &serde_json::to_vec(&request).unwrap()).is_none());
        }
        assert!(ops.calls.lock().unwrap().is_empty());
    }

    fn create_args() -> Value {
        json!({"title":"Review", "agent":"claude", "task":"Review changes", "edit":false})
    }

    #[test]
    fn oversize_task_rejected() {
        let ops = FakeOps::default();
        let mut args = create_args();
        args["task"] = json!("x".repeat(20001));
        let response = call(&ops, "team_create_worker", args);
        assert_eq!(response["result"]["isError"], true);
        assert!(response["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("20000"));
        assert!(ops.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn unknown_agent_rejected() {
        let ops = FakeOps::default();
        for agent in [json!("blank"), json!("other"), json!(1), Value::Null] {
            let mut args = create_args();
            args["agent"] = agent;
            assert_eq!(
                call(&ops, "team_create_worker", args)["result"]["isError"],
                true
            );
        }
        assert!(ops.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn op_error_is_tool_error() {
        let ops = FakeOps {
            fail: true,
            ..Default::default()
        };
        let response = call(&ops, "team_wait", json!({"worker":"w1"}));
        assert_eq!(response["result"]["isError"], true);
        assert_eq!(
            response["result"]["content"][0]["text"],
            "worker unavailable"
        );
        assert!(response.get("error").is_none());
    }

    #[test]
    fn string_and_number_ids_echoed() {
        let ops = FakeOps::default();
        for id in [
            json!("initialize-1"),
            json!(0),
            json!(-3),
            json!(1.5),
            json!(u64::MAX),
        ] {
            for method in ["initialize", "ping", "unknown"] {
                let response = reply(&ops, json!({"jsonrpc":"2.0", "id":id, "method":method}));
                assert_eq!(response["id"], id);
            }
        }
    }

    #[test]
    fn malformed_inputs_never_panic() {
        let ops = FakeOps::default();
        for (body, code) in [
            (b"{".to_vec(), -32700),
            (vec![0xff], -32700),
            (
                format!("{}0{}", "[".repeat(1000), "]".repeat(1000)).into_bytes(),
                -32700,
            ),
            (b"[]".to_vec(), -32600),
            (b"null".to_vec(), -32600),
            (b"42".to_vec(), -32600),
            (b"{}".to_vec(), -32600),
        ] {
            let response: Value =
                serde_json::from_slice(&handle(&ops, "lead-1", &body).unwrap()).unwrap();
            assert_eq!(response["error"]["code"], code);
            assert_eq!(response["id"], Value::Null);
        }
        for params in [Value::Null, json!([]), json!(7), json!("bad")] {
            let response = reply(
                &ops,
                json!({"jsonrpc":"2.0", "id":1, "method":"tools/call", "params":params}),
            );
            assert_eq!(response["result"]["isError"], true);
        }
    }

    #[test]
    fn id_null_missing_jsonrpc_and_huge_timeout() {
        let ops = FakeOps::default();
        for method in ["ping", "initialize", "tools/list", "no/such/method"] {
            let response = reply(&ops, json!({"jsonrpc":"2.0", "id":null, "method":method}));
            assert_eq!(response.get("id"), Some(&Value::Null), "{method}");
        }
        // without "jsonrpc":"2.0" nothing runs, not even a tool call
        for request in [
            json!({"id":1, "method":"ping"}),
            json!({"id":1, "method":"tools/call",
                "params":{"name":"team_stop", "arguments":{"worker":"w1"}}}),
        ] {
            let response = reply(&ops, request);
            assert_eq!(response["error"]["code"], -32600);
            assert!(response.get("result").is_none());
        }
        assert!(ops.calls.lock().unwrap().is_empty());
        // written as the client would: a float, the largest u64, a negative number
        for timeout in ["1e30", "18446744073709551615", "-5"] {
            let ops = FakeOps::default();
            let body = format!(
                r#"{{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{{"name":"team_wait","arguments":{{"worker":"w1","timeout_s":{timeout}}}}}}}"#
            );
            let answer = handle(&ops, "lead-1", body.as_bytes()).unwrap();
            let response: Value = serde_json::from_slice(&answer).unwrap();
            assert_eq!(response["id"], 9, "{timeout}");
            assert!(response.get("error").is_none(), "{timeout}");
            let calls = ops.calls.lock().unwrap();
            if response["result"]["isError"] == true {
                assert!(calls.is_empty(), "{timeout}");
            } else {
                assert_eq!(calls.len(), 1, "{timeout}");
                let seconds = calls[0]["timeout_s"].as_u64().unwrap();
                assert!((1..=600).contains(&seconds), "{timeout}: {seconds}");
            }
        }
    }

    #[test]
    fn schemas_and_protocol_versions() {
        let ops = FakeOps::default();
        for version in ["2025-06-18", "2025-03-26", "2024-11-05", "2025-11-25"] {
            let response = reply(
                &ops,
                json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"protocolVersion":version}}),
            );
            assert_eq!(
                response["result"]["protocolVersion"],
                if version == "2025-11-25" {
                    "2025-06-18"
                } else {
                    version
                }
            );
        }
        assert_eq!(
            reply(&ops, json!({"jsonrpc":"2.0", "id":1, "method":"ping"}))["result"],
            json!({})
        );
        let listed = reply(
            &ops,
            json!({"jsonrpc":"2.0", "id":1, "method":"tools/list"}),
        );
        let tools = listed["result"]["tools"].as_array().unwrap();
        for tool in tools {
            assert!(tool["description"]
                .as_str()
                .unwrap()
                .contains(tool["name"].as_str().unwrap()));
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
        let create = &tools[0]["inputSchema"]["properties"];
        assert_eq!(create["title"]["maxLength"], 60);
        assert_eq!(create["task"]["maxLength"], 20000);
        assert_eq!(create["agent"]["enum"], json!(["claude", "codex"]));
        assert_eq!(create["edit"]["type"], "boolean");
        assert_eq!(
            tools[1]["inputSchema"]["properties"]["text"]["maxLength"],
            20000
        );
        let timeout = &tools[2]["inputSchema"]["properties"]["timeout_s"];
        assert_eq!(
            timeout,
            &json!({"type":"integer", "minimum":1, "maximum":600, "default":600})
        );
    }

    #[test]
    fn validates_types_caps_and_dispatches_all_tools() {
        let ops = FakeOps::default();
        for agent in ["claude", "codex"] {
            let mut args = create_args();
            args["agent"] = json!(agent);
            args["title"] = json!("é".repeat(60));
            args["task"] = json!("😀".repeat(20000));
            assert_eq!(
                call(&ops, "team_create_worker", args)["result"]["isError"],
                false
            );
        }
        assert_eq!(
            call(&ops, "team_send", json!({"worker":"w2", "text":"hi"}))["result"]["isError"],
            false
        );
        assert_eq!(
            call(&ops, "team_status", json!({}))["result"]["isError"],
            false
        );
        assert_eq!(
            call(&ops, "team_stop", json!({"worker":"w2"}))["result"]["isError"],
            false
        );
        for (requested, expected) in [
            (json!(-5), 1),
            (json!(0), 1),
            (json!(601), 600),
            (json!(u64::MAX), 600),
            (json!(12), 12),
        ] {
            assert_eq!(
                call(
                    &ops,
                    "team_wait",
                    json!({"worker":"any", "timeout_s":requested})
                )["result"]["isError"],
                false
            );
            assert_eq!(
                ops.calls.lock().unwrap().last().unwrap()["timeout_s"],
                expected
            );
        }
        call(&ops, "team_wait", json!({"worker":"w1"}));
        assert_eq!(ops.calls.lock().unwrap().last().unwrap()["timeout_s"], 600);
        let valid_calls = ops.calls.lock().unwrap().len();
        for (name, args) in [
            (
                "team_send",
                json!({"worker":"w1", "text":"x".repeat(20001)}),
            ),
            ("team_send", json!({"worker":"w1", "text":false})),
            ("team_stop", json!({"worker":12})),
            ("team_stop", json!({"worker":"any"})),
            ("team_stop", json!({"worker":"../w1"})),
            ("team_wait", json!({"worker":"w1", "timeout_s":1.5})),
            ("team_wait", json!({"worker":"w1", "timeout_s":"5"})),
            ("team_wait", json!({"worker":"w1", "timeout_s":null})),
            ("missing_tool", json!({})),
            ("team_status", json!([])),
        ] {
            assert_eq!(call(&ops, name, args)["result"]["isError"], true, "{name}");
        }
        for (field, value) in [
            ("title", json!("x".repeat(61))),
            ("title", json!(3)),
            ("task", json!(false)),
            ("edit", json!("false")),
        ] {
            let mut args = create_args();
            args[field] = value;
            assert_eq!(
                call(&ops, "team_create_worker", args)["result"]["isError"],
                true
            );
        }
        for field in ["title", "agent", "task", "edit"] {
            let mut args = create_args();
            args.as_object_mut().unwrap().remove(field);
            assert_eq!(
                call(&ops, "team_create_worker", args)["result"]["isError"],
                true
            );
        }
        assert_eq!(ops.calls.lock().unwrap().len(), valid_calls);
        let calls = ops.calls.lock().unwrap();
        assert_eq!(calls[0]["agent"], "claude");
        assert_eq!(calls[1]["agent"], "codex");
        assert_eq!(
            calls[2],
            json!({"op":"send", "lead":"lead-1", "worker":"w2", "text":"hi"})
        );
        assert_eq!(calls[3], json!({"op":"status", "lead":"lead-1"}));
        assert_eq!(
            calls[4],
            json!({"op":"stop", "lead":"lead-1", "worker":"w2"})
        );
    }
}
