use super::{
    b64::b64_encode,
    event::{AgentEvent, PermissionDecision},
    preview, ts_to_rfc3339, Attachment, Inbound,
};
use crate::model::AgentCommand;
use crate::Result;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ClaudeParseState {
    msg_blocks: HashMap<String, usize>,
    stream_msg: Option<String>,
    /// The session id of the last `init`: the CLI repeats it every turn, and `/clear` is what changes it.
    session_id: Option<String>,
}

/// The `commands` of the reply to `initialize` (PROTOCOLS "Slash commands"): in the agent's order, each name once,
/// the internal ones (`__…`) left out.
fn commands(list: &[Value]) -> Vec<AgentCommand> {
    let mut seen = HashSet::new();
    list.iter()
        .filter_map(|c| {
            let name = c["name"]
                .as_str()
                .filter(|n| !n.is_empty() && !n.starts_with("__"))?;
            seen.insert(name).then(|| AgentCommand {
                name: name.into(),
                description: c["description"].as_str().unwrap_or_default().into(),
                argument_hint: c["argumentHint"]
                    .as_str()
                    .filter(|h| !h.is_empty())
                    .map(Into::into),
                aliases: c["aliases"]
                    .as_array()
                    .map(|a| a.iter().filter_map(Value::as_str).map(Into::into).collect())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

pub fn parse_line(line: &str, st: &mut ClaudeParseState) -> Vec<Inbound> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    let mut out = Vec::new();
    match v["type"].as_str().unwrap_or("") {
        "system" if v["subtype"] == "init" => {
            if let Some(id) = v["session_id"]
                .as_str()
                .filter(|id| st.session_id.as_deref() != Some(id))
            {
                st.session_id = Some(id.into());
                out.push(AgentEvent::SessionStarted {
                    agent_ref: id.into(),
                    model: v["model"].as_str().map(str::to_owned),
                });
            }
        }
        // /compact (the automatic compaction is expected to send the same line)
        "system" if v["subtype"] == "compact_boundary" => out.push(AgentEvent::Notice {
            text: "notice.compacted".into(),
        }),
        // /clear: the next `init` brings the new session id
        "conversation_reset" if v["trigger"] == "clear" => out.push(AgentEvent::Notice {
            text: "notice.cleared".into(),
        }),
        // the reply to our `initialize` is the only one that lists commands
        "control_response" => {
            if let Some(list) = v["response"]["response"]["commands"].as_array() {
                return vec![Inbound::Commands(commands(list))];
            }
        }
        "assistant" => {
            if let (Some(id), Some(blocks)) = (
                v["message"]["id"].as_str(),
                v["message"]["content"].as_array(),
            ) {
                for block in blocks {
                    let n = st.msg_blocks.entry(id.into()).or_default();
                    let block_id = format!("{id}:{n}");
                    *n += 1;
                    let event = match block["type"].as_str().unwrap_or("") {
                        "text" => block["text"]
                            .as_str()
                            .map(|text| AgentEvent::AssistantText {
                                id: block_id,
                                text: text.into(),
                            }),
                        "thinking" => Some(AgentEvent::Thinking {
                            id: block_id,
                            summary: None,
                        }),
                        "tool_use" => match (block["id"].as_str(), block["name"].as_str()) {
                            (Some(id), Some(name)) => Some(AgentEvent::ToolStarted {
                                id: id.into(),
                                name: name.into(),
                                input: block["input"].clone(),
                            }),
                            _ => None,
                        },
                        _ => None,
                    };
                    out.extend(event);
                }
            }
        }
        "user" => {
            if let Some(blocks) = v["message"]["content"].as_array() {
                for b in blocks.iter().filter(|b| b["type"] == "tool_result") {
                    if let Some(id) = b["tool_use_id"].as_str() {
                        out.push(AgentEvent::ToolFinished {
                            id: id.into(),
                            ok: !b["is_error"].as_bool().unwrap_or(false),
                            output_preview: preview(&b["content"]),
                        });
                    }
                }
            }
        }
        "control_request" if v["request"]["subtype"] == "can_use_tool" => {
            if let (Some(id), Some(tool)) =
                (v["request_id"].as_str(), v["request"]["tool_name"].as_str())
            {
                return vec![Inbound::PermissionAsk {
                    request_id: id.into(),
                    tool: tool.into(),
                    input: v["request"]["input"].clone(),
                }];
            }
        }
        "stream_event" => {
            let ev = &v["event"];
            if ev["type"] == "message_start" {
                st.stream_msg = ev["message"]["id"].as_str().map(str::to_owned);
            } else if ev["type"] == "content_block_delta" && ev["delta"]["type"] == "text_delta" {
                if let (Some(id), Some(text)) = (&st.stream_msg, ev["delta"]["text"].as_str()) {
                    out.push(AgentEvent::AssistantDelta {
                        id: id.clone(),
                        delta: text.into(),
                    });
                }
            } else if ev["type"] == "message_stop" {
                st.stream_msg = None;
            }
        }
        "rate_limit_event" => {
            let info = &v["rate_limit_info"];
            if let (Some(window), Some(used)) =
                (info["rateLimitType"].as_str(), info["utilization"].as_f64())
            {
                out.push(AgentEvent::RateLimit {
                    window: window.into(),
                    used_percent: used * 100.0,
                    resets_at: info["resetsAt"].as_i64().map(ts_to_rfc3339),
                });
            }
        }
        "result" => {
            out.push(AgentEvent::TurnCompleted {
                duration_ms: v["duration_ms"].as_u64(),
                input_tokens: v["usage"]["input_tokens"].as_u64(),
                output_tokens: v["usage"]["output_tokens"].as_u64(),
                cost_usd: v["total_cost_usd"].as_f64(),
            });
            // Interrupted tool execution has no result text; it completes the turn without an error.
            if v["is_error"] == true
                && !(v["subtype"] == "error_during_execution"
                    && v["result"].as_str().is_none_or(str::is_empty))
            {
                let message = v["result"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| v["subtype"].as_str())
                    .unwrap_or("Claude reported an error");
                out.push(AgentEvent::Error {
                    message: message.into(),
                });
            }
            st.msg_blocks.clear();
            st.stream_msg = None;
        }
        _ => {}
    }
    out.into_iter().map(Inbound::Event).collect()
}

pub fn encode_initialize(request_id: &str) -> String {
    json!({"type":"control_request","request_id":request_id,"request":{"subtype":"initialize"}})
        .to_string()
}

pub fn encode_interrupt(request_id: &str) -> String {
    json!({"type":"control_request","request_id":request_id,"request":{"subtype":"interrupt"}})
        .to_string()
}

pub fn encode_permission(
    request_id: &str,
    decision: &PermissionDecision,
    original_input: &Value,
) -> String {
    let response = match decision {
        PermissionDecision::Allow => json!({"behavior":"allow","updatedInput":original_input}),
        PermissionDecision::Deny { reason } => {
            json!({"behavior":"deny","message":reason.as_deref().unwrap_or("Denied by user")})
        }
    };
    json!({"type":"control_response","response":{"subtype":"success","request_id":request_id,"response":response}}).to_string()
}

pub fn encode_user(text: &str, attachments: &[Attachment]) -> Result<String> {
    let content = if attachments.is_empty() {
        json!(text)
    } else {
        let mut text = text.to_owned();
        for a in attachments {
            if let Attachment::File { path } = a {
                text.push_str(&format!("\n@{}", path.display()));
            }
        }
        let mut blocks = vec![json!({"type":"text","text":text})];
        for a in attachments {
            if let Attachment::Image { path, media_type } = a {
                blocks.push(json!({"type":"image","source":{"type":"base64","media_type":media_type,"data":b64_encode(&std::fs::read(path)?)}}));
            }
        }
        json!(blocks)
    };
    Ok(json!({"type":"user","message":{"role":"user","content":content}}).to_string())
}

pub struct ClaudeHandle {
    process: super::process::LineProcess,
    pending: std::sync::Arc<std::sync::Mutex<HashMap<String, Value>>>,
    next_interrupt: u64,
}

impl ClaudeHandle {
    pub fn spawn(opts: super::SpawnOptions, on_inbound: super::InboundFn) -> Result<ClaudeHandle> {
        use std::sync::{Arc, Mutex};
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let mut state = ClaudeParseState::default();
        let reader_inbound = on_inbound.clone();
        let mut args: Vec<String> = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-mode",
            "manual",
            "--permission-prompt-tool",
            "stdio",
            "--include-partial-messages",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        if let Some(model) = opts.model {
            args.extend(["--model".into(), model]);
        }
        if let Some(resume) = opts.resume_ref {
            args.extend(["--resume".into(), resume]);
        }
        let mut env = opts
            .account
            .as_ref()
            .map(crate::accounts::account_env)
            .unwrap_or_default();
        env.extend(opts.extra_env);
        let process = super::process::LineProcess::spawn(
            opts.program
                .as_deref()
                .unwrap_or_else(|| std::path::Path::new("claude")),
            &args,
            &opts.cwd,
            &env,
            Box::new(move |line| {
                for inbound in parse_line(&line, &mut state) {
                    if let Inbound::PermissionAsk {
                        request_id, input, ..
                    } = &inbound
                    {
                        reader_pending
                            .lock()
                            .unwrap()
                            .insert(request_id.clone(), input.clone());
                    }
                    reader_inbound(inbound);
                }
            }),
            Box::new(move |code| on_inbound(Inbound::Event(AgentEvent::Exited { code }))),
        )?;
        process.write_line(&encode_initialize("init-1"))?;
        Ok(Self {
            process,
            pending,
            next_interrupt: 0,
        })
    }
}

impl super::AgentHandle for ClaudeHandle {
    fn send(&mut self, text: &str, attachments: &[String]) -> Result<()> {
        let attachments = attachments
            .iter()
            .map(|p| Attachment::from_path(p))
            .collect::<Result<Vec<_>>>()?;
        self.process.write_line(&encode_user(text, &attachments)?)
    }

    fn steer(&mut self, text: &str, attachments: &[String]) -> Result<()> {
        self.send(text, attachments)
    }

    fn interrupt(&mut self) -> Result<()> {
        self.next_interrupt += 1;
        self.process
            .write_line(&encode_interrupt(&format!("int-{}", self.next_interrupt)))
    }

    fn answer_permission(&mut self, request_id: &str, decision: &PermissionDecision) -> Result<()> {
        let mut pending = self.pending.lock().unwrap();
        let input = pending
            .get(request_id)
            .ok_or_else(|| crate::CoreError::NotFound(request_id.into()))?;
        self.process
            .write_line(&encode_permission(request_id, decision, input))?;
        pending.remove(request_id);
        Ok(())
    }

    fn shutdown(&mut self) {
        self.process.kill_tree();
    }
}

#[cfg(test)]
mod tests {
    fn replay(name: &str) -> Vec<Inbound> {
        let mut st = Default::default();
        cli_to_host(name)
            .iter()
            .flat_map(|line| parse_line(line, &mut st))
            .collect()
    }
    #[test]
    fn replay_deny() {
        assert!(replay("claude-deny.jsonl").iter().any(|i| matches!(
            i,
            Inbound::Event(AgentEvent::ToolFinished { ok: false, .. })
        )));
    }
    #[test]
    fn replay_partial() {
        let all = replay("claude-partial.jsonl");
        let id = all
            .iter()
            .find_map(|i| match i {
                Inbound::Event(AgentEvent::AssistantDelta { id, .. }) => Some(id),
                _ => None,
            })
            .unwrap();
        assert!(all.iter().any(|i| matches!(i, Inbound::Event(AgentEvent::AssistantText { id: text_id, .. }) if text_id.starts_with(&format!("{id}:")))));
    }
    #[test]
    fn replay_interrupt() {
        assert!(matches!(
            replay("claude-interrupt.jsonl").last(),
            Some(Inbound::Event(AgentEvent::TurnCompleted { .. }))
        ));
    }
    #[test]
    fn replay_steer() {
        assert!(replay("claude-steer.jsonl").iter().any(|i| matches!(i, Inbound::Event(AgentEvent::ToolStarted { name, .. }) if name == "PowerShell")));
    }
    #[test]
    fn replay_image() {
        assert!(replay("claude-image.jsonl").iter().any(
            |i| matches!(i, Inbound::Event(AgentEvent::AssistantText { text, .. }) if text == "Red")
        ));
    }
    #[test]
    fn repeated_init_emits_once() {
        let mut st = Default::default();
        let line = r#"{"type":"system","subtype":"init","session_id":"s"}"#;
        assert_eq!(parse_line(line, &mut st).len(), 1);
        assert!(parse_line(line, &mut st).is_empty());
    }
    // S-CH-10
    #[test]
    fn the_initialize_reply_lists_the_commands_of_the_agent() {
        let all = replay("claude-commands.jsonl");
        let commands = all
            .iter()
            .find_map(|i| match i {
                Inbound::Commands(commands) => Some(commands),
                _ => None,
            })
            .expect("the reply to initialize carries the commands");
        assert_eq!(commands.len(), 58, "59 are listed, one is internal");
        assert_eq!(
            commands[0],
            AgentCommand {
                name: "shout".into(),
                description: "Reply with the single word OK in upper case (project)".into(),
                argument_hint: None,
                aliases: vec![]
            }
        );
        let by_name = |name: &str| {
            commands
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("no /{name}"))
        };
        assert_eq!(by_name("greet").argument_hint.as_deref(), Some("<name>"));
        assert_eq!(by_name("team:ping").description, "Answer pong (project)");
        assert_eq!(by_name("usage").aliases, ["cost", "stats"]);
        assert!(by_name("compact").argument_hint.is_some());
        assert!(commands.iter().all(|c| !c.name.starts_with("__")));
    }
    // S-CH-10
    #[test]
    fn a_command_listed_twice_is_offered_once_and_only_the_initialize_reply_is_a_list() {
        let reply = json!({"type":"control_response","response":{"subtype":"success","request_id":"i","response":{"commands":[
            {"name":"code-review","description":"first","argumentHint":""},
            {"name":"code-review","description":"second","argumentHint":"[x]"},
            {"name":"","description":"nameless","argumentHint":""}]}}})
        .to_string();
        let Some(Inbound::Commands(commands)) = parse_line(&reply, &mut Default::default()).pop()
        else {
            panic!("a list")
        };
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].description, "first");
        let ack = r#"{"type":"control_response","response":{"subtype":"success","request_id":"int-1","response":{"still_queued":[]}}}"#;
        assert!(parse_line(ack, &mut Default::default()).is_empty());
    }
    // S-CH-10
    #[test]
    fn compacting_and_clearing_each_leave_a_notice_and_the_summary_is_not_shown() {
        let notices: Vec<String> = replay("claude-commands.jsonl")
            .into_iter()
            .filter_map(|i| match i {
                Inbound::Event(AgentEvent::Notice { text }) => Some(text),
                _ => None,
            })
            .collect();
        assert_eq!(notices, ["notice.compacted", "notice.cleared"]);
        assert!(replay("claude-commands.jsonl").iter().all(|i| !matches!(
            i,
            Inbound::Event(AgentEvent::AssistantText { text, .. }) if text.contains("summary") || text.contains("Compacted")
        )));
    }
    // S-CH-10
    #[test]
    fn the_answer_of_a_local_command_is_an_agent_message() {
        assert!(replay("claude-commands.jsonl").iter().any(|i| matches!(
            i,
            Inbound::Event(AgentEvent::AssistantText { text, .. }) if text == "Set model to `Haiku 5.5` for this session only"
        )));
    }
    // S-CH-10
    #[test]
    fn clear_gives_the_conversation_a_new_agent_ref() {
        let refs: Vec<String> = replay("claude-commands.jsonl")
            .into_iter()
            .filter_map(|i| match i {
                Inbound::Event(AgentEvent::SessionStarted { agent_ref, .. }) => Some(agent_ref),
                _ => None,
            })
            .collect();
        assert_eq!(
            refs.len(),
            2,
            "one at the start, one after /clear: {refs:?}"
        );
        assert_ne!(refs[0], refs[1]);
    }
    #[test]
    fn preview_counts_unicode_characters() {
        let content = "ế".repeat(401);
        let line = json!({"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":[{"type":"text","text":content}]}]}}).to_string();
        assert_eq!(
            parse_line(&line, &mut Default::default()),
            vec![Inbound::Event(AgentEvent::ToolFinished {
                id: "t".into(),
                ok: true,
                output_preview: "ế".repeat(400)
            })]
        );
    }
    use super::*;
    use crate::agents::{
        event::{AgentEvent, PermissionDecision},
        fixtures::{cli_to_host, host_to_cli, kind_name},
        Attachment, Inbound,
    };
    use crate::model::AgentCommand;
    use serde_json::{json, Value};
    fn ev(lines: &[String], i: usize, st: &mut ClaudeParseState) -> Vec<Inbound> {
        parse_line(&lines[i], st)
    }
    // cli_to_host() keeps only cli->host rows: index 0 = file row 2 (control_response) … index 10 = file row 13 (result); 11 rows in total
    #[test]
    fn init_emits_session_started() {
        let l = cli_to_host("claude-stream-json-permission.jsonl");
        let mut st = Default::default();
        assert!(ev(&l, 0, &mut st).is_empty()); // control_response ack ignored
        assert_eq!(
            ev(&l, 1, &mut st),
            vec![Inbound::Event(AgentEvent::SessionStarted {
                agent_ref: "71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b".into(),
                model: Some("claude-haiku-5-5".into())
            })]
        );
    }
    #[test]
    fn tool_use_then_permission_then_result() {
        let l = cli_to_host("claude-stream-json-permission.jsonl");
        let mut st = Default::default();
        let all: Vec<Inbound> = l.iter().flat_map(|x| parse_line(x, &mut st)).collect();
        let kinds: Vec<&str> = all.iter().map(kind_name).collect(); // kind_name: test helper → snake_case variant name, "permission_ask" for PermissionAsk
        assert_eq!(
            kinds,
            [
                "session_started",
                "tool_started",
                "rate_limit",
                "permission_ask",
                "tool_finished",
                "thinking",
                "assistant_text",
                "turn_completed"
            ]
        );
        match &all[1] {
            Inbound::Event(AgentEvent::ToolStarted { id, name, input }) => {
                assert_eq!(id, "toolu_019aB53i9BacAtZmbRrkhrEh");
                assert_eq!(name, "Write");
                assert_eq!(input["file_path"], "C:\\work\\hello.txt");
            }
            _ => panic!(),
        }
        assert_eq!(
            all[2],
            Inbound::Event(AgentEvent::RateLimit {
                window: "seven_day".into(),
                used_percent: 82.0,
                resets_at: Some("2026-11-17T19:00:00Z".into())
            })
        );
        match &all[3] {
            Inbound::PermissionAsk {
                request_id,
                tool,
                input,
            } => {
                assert_eq!(request_id, "1bba100b-5007-4d3b-b0c4-22a95212c02d");
                assert_eq!(tool, "Write");
                assert_eq!(input["content"], "hi");
            }
            _ => panic!(),
        }
        match &all[4] {
            Inbound::Event(AgentEvent::ToolFinished {
                id,
                ok,
                output_preview,
            }) => {
                assert_eq!(id, "toolu_019aB53i9BacAtZmbRrkhrEh");
                assert!(*ok);
                assert!(
                    output_preview.starts_with("File created successfully at: C:\\work\\hello.txt")
                );
            }
            _ => panic!(),
        }
        assert!(
            matches!(&all[5], Inbound::Event(AgentEvent::Thinking { id, summary: None }) if id == "msg_011Ch6jDFDpSPYyS3QXzTEHi:0")
        );
        assert!(
            matches!(&all[6], Inbound::Event(AgentEvent::AssistantText { id, text }) if id == "msg_011Ch6jDFDpSPYyS3QXzTEHi:1" && text.starts_with("Created `hello.txt`"))
        );
        assert_eq!(
            all[7],
            Inbound::Event(AgentEvent::TurnCompleted {
                duration_ms: Some(6083),
                input_tokens: Some(4),
                output_tokens: Some(260),
                cost_usd: Some(0.00840861)
            })
        );
    }
    #[test]
    fn error_result_adds_error_event() {
        let out = parse_line(
            r#"{"type":"result","is_error":true,"result":"boom","duration_ms":1}"#,
            &mut Default::default(),
        );
        assert!(
            matches!(out.last(), Some(Inbound::Event(AgentEvent::Error { message })) if message == "boom")
        );
    }
    #[test]
    fn stream_deltas_use_message_id() {
        let mut st = Default::default();
        parse_line(
            r#"{"type":"stream_event","event":{"type":"message_start","message":{"id":"msg_X"}}}"#,
            &mut st,
        );
        assert_eq!(
            parse_line(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}}"#,
                &mut st
            ),
            vec![Inbound::Event(AgentEvent::AssistantDelta {
                id: "msg_X".into(),
                delta: "Hel".into()
            })]
        );
    }
    #[test]
    fn garbage_lines_are_ignored() {
        let mut st = Default::default();
        for l in [
            "",
            "not json",
            "{",
            r#"{"type":"system","subtype":"thinking_tokens"}"#,
            r#"{"type":"system","subtype":"hook_started"}"#,
            r#"{"type":"assistant"}"#,
        ] {
            assert!(parse_line(l, &mut st).is_empty(), "{l}");
        }
    }
    #[test]
    fn encoders_match_fixture() {
        let h = host_to_cli("claude-stream-json-permission.jsonl");
        let j = |s: String| serde_json::from_str::<Value>(&s).unwrap();
        assert_eq!(j(encode_initialize("init1")), h[0]);
        assert_eq!(j(encode_user("Create a file named hello.txt containing the word hi. Use the Write tool. Do nothing else.", &[]).unwrap()), h[1]);
        assert_eq!(
            j(encode_permission(
                "1bba100b-5007-4d3b-b0c4-22a95212c02d",
                &PermissionDecision::Allow,
                &json!({"file_path":"C:\\work\\hello.txt","content":"hi"})
            )),
            h[2]
        );
        let d = j(encode_permission(
            "r",
            &PermissionDecision::Deny { reason: None },
            &json!({}),
        ));
        assert_eq!(
            d["response"]["response"],
            json!({"behavior":"deny","message":"Denied by user"})
        );
        let d = j(encode_permission(
            "r",
            &PermissionDecision::Deny {
                reason: Some("not now".into()),
            },
            &json!({}),
        ));
        assert_eq!(d["response"]["response"]["message"], "not now");
        assert_eq!(
            j(encode_interrupt("i1")),
            json!({"type":"control_request","request_id":"i1","request":{"subtype":"interrupt"}})
        );
        assert!(!encode_user("x", &[]).unwrap().contains('\n'));
    }
    #[test]
    fn encode_user_keeps_unicode_and_attachments() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.PNG");
        std::fs::write(&png, [0x89, b'P', b'N', b'G']).unwrap();
        let md = dir.path().join("notes.md");
        std::fs::write(&md, "x").unwrap();
        let atts = [
            Attachment::from_path(png.to_str().unwrap()).unwrap(),
            Attachment::from_path(md.to_str().unwrap()).unwrap(),
        ];
        let v: Value =
            serde_json::from_str(&encode_user("Sửa lỗi đơn hàng", &atts).unwrap()).unwrap();
        let c = &v["message"]["content"];
        assert_eq!(c[0]["type"], "text");
        assert!(c[0]["text"]
            .as_str()
            .unwrap()
            .starts_with("Sửa lỗi đơn hàng"));
        assert!(c[0]["text"]
            .as_str()
            .unwrap()
            .contains(&format!("@{}", md.display())));
        assert_eq!(
            c[1],
            json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw=="}})
        );
        assert!(Attachment::from_path("C:/missing.png").is_err());
    }
}
