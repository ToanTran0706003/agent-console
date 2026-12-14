use super::{
    b64::b64_encode,
    event::{AgentEvent, AskOption, AskQuestion, PermissionDecision, TaskStatus},
    preview, ts_to_rfc3339, Attachment, Inbound, ModeChange, SpawnOptions,
};
use crate::model::{AgentCommand, AgentModel, PermissionMode};
use crate::sessions::peek::{input_summary, truncate_summary};
use crate::Result;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ClaudeParseState {
    msg_blocks: HashMap<String, usize>,
    stream_msg: Option<String>,
    pending_tools: HashMap<String, String>,
    /// The session id of the last `init`: the CLI repeats it every turn, and `/clear` is what changes it.
    session_id: Option<String>,
    /// Tool ids of the subagents started (`task_started`): the CLI also sends `task_notification` for a plain tool
    /// that is stopped, which is not a subagent.
    tasks: HashSet<String>,
    /// S-SW-11: the last refusal (PROTOCOLS "Usage limits" C1) as the `LimitReached` a failed turn ends with, and its
    /// reset in epoch seconds; a later `rate_limit_event` replaces it.
    limit: Option<(AgentEvent, Option<i64>)>,
    /// Epoch seconds that stand for now, for tests; `None` is the system clock.
    clock: Option<i64>,
    /// S-CH-19: the conversation this run resumes (`SpawnOptions::resume_ref`), the only one it may name as missing.
    resume_ref: Option<String>,
}

/// S-CH-19: one whole line of `text`, trimmed at the end, is exactly Claude's refusal to resume `agent_ref`
/// (PROTOCOLS "Missing conversation"). Any other text, another id, or the words inside a longer line: false.
pub(crate) fn missing_conversation(text: &str, agent_ref: &str) -> bool {
    text.lines().any(|line| {
        line.trim_end()
            .strip_prefix("No conversation found with session ID: ")
            == Some(agent_ref)
    })
}

/// What the end of the agent's process adds: its `Exited`, whose stderr tail only an exit with a code other than 0
/// carries (S-CH-8), and before it `ConversationMissing` when that tail refuses the conversation this run resumed
/// (S-CH-19).
fn exit_events(
    code: Option<i32>,
    stderr_tail: Option<String>,
    resume_ref: Option<&str>,
) -> Vec<AgentEvent> {
    let stderr_tail = stderr_tail.filter(|_| code != Some(0));
    let missing = resume_ref.filter(|agent_ref| {
        stderr_tail
            .as_deref()
            .is_some_and(|tail| missing_conversation(tail, agent_ref))
    });
    missing
        .map(|agent_ref| AgentEvent::ConversationMissing {
            agent_ref: agent_ref.into(),
        })
        .into_iter()
        .chain([AgentEvent::Exited {
            code,
            run_id: None,
            stderr_tail,
        }])
        .collect()
}

/// The model a Claude limit window covers (PROTOCOLS "Usage limits", per model): the CLI's own labels only. Every other
/// type is None, `seven_day_sonnet` included: on some plans the CLI calls it the weekly limit.
fn limit_model(window: &str) -> Option<&'static str> {
    match window {
        "seven_day_opus" => Some("opus"),
        "seven_day_overage_included" => Some("fable"),
        _ => None,
    }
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

/// The name the CLI knows a mode by in `set_permission_mode`.
fn mode_name(mode: PermissionMode) -> &'static str {
    match mode {
        PermissionMode::Ask => "default",
        PermissionMode::AcceptEdits => "acceptEdits",
        PermissionMode::Plan => "plan",
        PermissionMode::Bypass => "bypassPermissions",
    }
}

/// The mode a name the CLI reports stands for; `None` for the modes the app has no name for (`auto`, `dontAsk`).
fn reported_mode(name: &Value) -> Option<PermissionMode> {
    match name.as_str()? {
        "default" | "manual" => Some(PermissionMode::Ask),
        "acceptEdits" => Some(PermissionMode::AcceptEdits),
        "plan" => Some(PermissionMode::Plan),
        "bypassPermissions" => Some(PermissionMode::Bypass),
        _ => None,
    }
}

/// The ids of our `set_permission_mode` requests are this and a number, so a refusal can be told from any other error reply.
const MODE_REQUEST: &str = "mode";

fn file_changes(tool: &str, tool_use_id: &str, result: &serde_json::Value) -> Vec<AgentEvent> {
    let path = match tool {
        "Edit" | "Write" | "MultiEdit" => result["filePath"].as_str(),
        "NotebookEdit" => result["notebook_path"].as_str(),
        _ => None,
    };
    let Some(path) = path.filter(|path| !path.is_empty()) else {
        return vec![];
    };

    let hunks: Vec<_> = result["structuredPatch"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|hunk| {
            let old_start = hunk["oldStart"].as_u64()?;
            let old_lines = hunk["oldLines"].as_u64()?;
            let new_start = hunk["newStart"].as_u64()?;
            let new_lines = hunk["newLines"].as_u64()?;
            let lines: Vec<_> = hunk["lines"]
                .as_array()?
                .iter()
                .map(Value::as_str)
                .collect::<Option<_>>()?;
            let mut text = format!("@@ -{old_start},{old_lines} +{new_start},{new_lines} @@");
            for line in lines {
                text.push('\n');
                text.push_str(line);
            }
            Some(text)
        })
        .collect();

    vec![AgentEvent::FileChanged {
        id: format!("{tool_use_id}:0"),
        path: path.into(),
        kind: if result["type"] == "create" {
            "add"
        } else {
            "modify"
        }
        .into(),
        diff: (!hunks.is_empty()).then(|| hunks.join("\n")),
    }]
}

pub fn parse_line(line: &str, st: &mut ClaudeParseState) -> Vec<Inbound> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    let mut out = Vec::new();
    // The CLI tells its mode in the answer to a request, in each `init` and in the `status` lines (S-PM-1).
    let mut mode = None;
    // S-CH-20: the turn this `result` ends failed (not on a limit, not interrupted).
    let mut failed = false;
    match v["type"].as_str().unwrap_or("") {
        "system" if v["subtype"] == "status" => mode = reported_mode(&v["permissionMode"]),
        "system" if v["subtype"] == "init" => {
            mode = reported_mode(&v["permissionMode"]);
            if let Some(id) = v["session_id"]
                .as_str()
                .filter(|id| st.session_id.as_deref() != Some(id))
            {
                st.session_id = Some(id.into());
                out.push(AgentEvent::SessionStarted {
                    agent_ref: id.into(),
                    model: v["model"].as_str().map(str::to_owned),
                    run_id: None,
                });
            }
        }
        // /compact (the automatic compaction is expected to send the same line)
        "system" if v["subtype"] == "compact_boundary" => out.push(AgentEvent::Notice {
            text: "notice.compacted".into(),
        }),
        "system" => {
            if let Some(id) = v["tool_use_id"].as_str().filter(|id| !id.is_empty()) {
                let known = st.tasks.contains(id);
                let event = match v["subtype"].as_str() {
                    // A subagent, or a shell the agent left running in the background; a foreground tool is
                    // already its own tool row.
                    Some("task_started")
                        if v["task_type"] == "local_agent"
                            || v["subagent_type"].is_string()
                            || v["is_backgrounded"] == true =>
                    {
                        st.tasks.insert(id.into());
                        Some(AgentEvent::TaskStarted {
                            id: id.into(),
                            description: v["description"].as_str().unwrap_or_default().into(),
                            agent_type: v["subagent_type"].as_str().map(str::to_owned),
                            background: v["is_backgrounded"].as_bool().unwrap_or_default(),
                        })
                    }
                    Some("task_progress") if known => Some(AgentEvent::TaskProgress {
                        id: id.into(),
                        description: v["description"].as_str().unwrap_or_default().into(),
                        usage: serde_json::from_value(v["usage"].clone()).ok(),
                        last_tool: v["last_tool_name"].as_str().map(str::to_owned),
                    }),
                    Some("task_notification") if st.tasks.remove(id) => {
                        Some(AgentEvent::TaskFinished {
                            id: id.into(),
                            status: match v["status"].as_str() {
                                Some("completed") => TaskStatus::Completed,
                                Some("stopped") => TaskStatus::Stopped,
                                _ => TaskStatus::Failed,
                            },
                            summary: v["summary"].as_str().map(str::to_owned),
                            usage: serde_json::from_value(v["usage"].clone()).ok(),
                        })
                    }
                    _ => None,
                };
                out.extend(event);
            }
        }
        // /clear: the next `init` brings the new session id
        "conversation_reset" if v["trigger"] == "clear" => out.push(AgentEvent::Notice {
            text: "notice.cleared".into(),
        }),
        // the reply to our `initialize` is the only one that lists commands
        "control_response" => {
            let response = &v["response"]["response"];
            let mut controls = Vec::new();
            if let Some(list) = v["response"]["response"]["commands"].as_array() {
                controls.push(Inbound::Commands(commands(list)));
            }
            if let Some(list) = response["models"].as_array() {
                controls.push(Inbound::Models(catalog(list)));
            }
            if !controls.is_empty() {
                return controls;
            }
            if let (Some(used_tokens), Some(max_tokens), Some(percent)) = (
                response["totalTokens"].as_u64(),
                response["maxTokens"].as_u64(),
                response["percentage"].as_f64(),
            ) {
                if max_tokens > 0 && percent.is_finite() && percent >= 0.0 {
                    out.push(AgentEvent::ContextUsage {
                        used_tokens,
                        max_tokens,
                        percent,
                    });
                }
            }
            mode = reported_mode(&v["response"]["response"]["mode"]);
            if v["response"]["subtype"] == "error"
                && v["response"]["request_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("mode-"))
            {
                out.push(AgentEvent::Notice {
                    text: "notice.permission_mode_refused".into(),
                });
            }
        }
        "assistant" | "user"
            if v["parent_tool_use_id"]
                .as_str()
                .is_some_and(|id| !id.is_empty()) =>
        {
            let task_id = v["parent_tool_use_id"].as_str().unwrap();
            if let Some(blocks) = v["message"]["content"].as_array() {
                for block in blocks {
                    let event = if v["type"] == "assistant" {
                        if let Some(msg_id) = v["message"]["id"].as_str() {
                            let n = st.msg_blocks.entry(msg_id.into()).or_default();
                            let block_id = format!("{msg_id}:{n}");
                            *n += 1;
                            match block["type"].as_str().unwrap_or("") {
                                "tool_use" => {
                                    match (block["id"].as_str(), block["name"].as_str()) {
                                        (Some(id), Some(name)) => Some(AgentEvent::TaskStep {
                                            task_id: task_id.into(),
                                            id: id.into(),
                                            tool: Some(name.into()),
                                            text: input_summary(&block["input"]),
                                            ok: None,
                                            model: v["message"]["model"]
                                                .as_str()
                                                .map(str::to_owned),
                                        }),
                                        _ => None,
                                    }
                                }
                                "text" => block["text"].as_str().map(|text| AgentEvent::TaskStep {
                                    task_id: task_id.into(),
                                    id: block_id,
                                    tool: None,
                                    text: text.into(),
                                    ok: None,
                                    model: v["message"]["model"].as_str().map(str::to_owned),
                                }),
                                _ => None,
                            }
                        } else {
                            None
                        }
                    } else if block["type"] == "tool_result" {
                        block["tool_use_id"]
                            .as_str()
                            .map(|id| AgentEvent::TaskStep {
                                task_id: task_id.into(),
                                id: id.into(),
                                tool: None,
                                text: truncate_summary(&preview(&block["content"])),
                                ok: Some(!block["is_error"].as_bool().unwrap_or(false)),
                                model: None,
                            })
                    } else {
                        None
                    };
                    out.extend(event);
                }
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
                            (Some(id), Some(name)) => {
                                st.pending_tools.insert(id.into(), name.into());
                                Some(AgentEvent::ToolStarted {
                                    id: id.into(),
                                    name: name.into(),
                                    input: block["input"].clone(),
                                })
                            }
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
                let results = blocks.iter().filter(|b| b["type"] == "tool_result");
                // The top-level result has no tool id; it belongs to a block only if there is exactly one.
                let unambiguous = results.clone().take(2).count() == 1;
                for b in results {
                    if let Some(id) = b["tool_use_id"].as_str() {
                        let ok = !b["is_error"].as_bool().unwrap_or(false);
                        out.push(AgentEvent::ToolFinished {
                            id: id.into(),
                            ok,
                            output_preview: preview(&b["content"]),
                        });
                        if let Some(tool) =
                            st.pending_tools.remove(id).filter(|_| ok && unambiguous)
                        {
                            out.extend(file_changes(&tool, id, &v["tool_use_result"]));
                        }
                    }
                }
            }
        }
        "control_request" if v["request"]["subtype"] == "can_use_tool" => {
            if let (Some(id), Some(tool)) =
                (v["request_id"].as_str(), v["request"]["tool_name"].as_str())
            {
                if tool == "AskUserQuestion" {
                    let questions = ask_questions(&v["request"]["input"]);
                    // nothing to show means nothing to answer: leave it to the permission card, which can refuse it
                    if !questions.is_empty() {
                        return vec![Inbound::QuestionAsk {
                            request_id: id.into(),
                            questions,
                        }];
                    }
                }
                return vec![Inbound::PermissionAsk {
                    request_id: id.into(),
                    tool: tool.into(),
                    input: v["request"]["input"].clone(),
                    choices: if v["request"]["permission_suggestions"]
                        .as_array()
                        .is_some_and(|s| !s.is_empty())
                    {
                        vec![PermissionDecision::AllowAlways]
                    } else {
                        vec![]
                    },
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
            out.extend(rate_limits(info));
            // S-SW-11: only the top-level status refuses requests (C1); any other event replaces a refusal (C4).
            st.limit = (info["status"] == "rejected").then(|| {
                let window = info["rateLimitType"].as_str();
                let resets = info["resetsAt"].as_i64();
                (
                    AgentEvent::LimitReached {
                        window: window.map(Into::into),
                        model: window.and_then(limit_model).map(Into::into),
                        resets_at: resets.map(ts_to_rfc3339),
                        message: None,
                    },
                    resets,
                )
            });
        }
        "result" => {
            let usage = &v["usage"];
            let input_tokens = [
                usage["input_tokens"].as_u64(),
                usage["cache_creation_input_tokens"].as_u64(),
                usage["cache_read_input_tokens"].as_u64(),
            ]
            .into_iter()
            .flatten()
            .reduce(u64::saturating_add);
            // S-SW-11 (C2): a failed turn while a refusal holds ends as that limit, not as an error.
            let now = st.clock.unwrap_or_else(|| chrono::Utc::now().timestamp());
            // The CLI's own words about it are the `result` text ("You've hit your 5-hour limit · resets …").
            let limit = st
                .limit
                .as_ref()
                .filter(|(_, resets)| v["is_error"] == true && resets.is_none_or(|at| at > now))
                .map(|(event, _)| {
                    let mut event = event.clone();
                    if let AgentEvent::LimitReached { message, .. } = &mut event {
                        *message = v["result"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(Into::into);
                    }
                    event
                });
            let limited = limit.is_some();
            out.extend(limit);
            out.push(AgentEvent::TurnCompleted {
                duration_ms: v["duration_ms"].as_u64(),
                input_tokens,
                output_tokens: usage["output_tokens"].as_u64(),
                cost_usd: v["total_cost_usd"].as_f64(),
            });
            // S-CH-19 (CEO decision 2): a `result` before any `init` whose `errors` refuse the conversation this run
            // resumes names it instead of an error.
            let missing = st
                .resume_ref
                .as_deref()
                .filter(|agent_ref| {
                    st.session_id.is_none()
                        && v["errors"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str)
                            .any(|error| missing_conversation(error, agent_ref))
                })
                .map(str::to_owned);
            // Interrupted tool execution has no result text; it completes the turn without an error.
            failed = missing.is_some()
                || (!limited
                    && v["is_error"] == true
                    && !(v["subtype"] == "error_during_execution"
                        && v["result"].as_str().is_none_or(str::is_empty)));
            if let Some(agent_ref) = missing {
                out.push(AgentEvent::ConversationMissing { agent_ref });
            } else if failed {
                let message = v["result"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| v["subtype"].as_str())
                    // C5: a key the UI translates ("notice.agent_error"); the CLI's own text above stays raw
                    .unwrap_or("notice.agent_error");
                out.push(AgentEvent::Error {
                    message: message.into(),
                });
            }
            st.msg_blocks.clear();
            st.stream_msg = None;
            st.pending_tools.clear();
        }
        _ => {}
    }
    let mut inbound: Vec<Inbound> = out.into_iter().map(Inbound::Event).collect();
    if failed {
        super::turn_failed(&mut inbound);
    }
    inbound.extend(mode.map(Inbound::Mode));
    inbound
}

/// S-ST-1: one `RateLimit` per window a `rate_limit_event` reports (PROTOCOLS, Claude "CLI → host"). Every entry of
/// `unifiedWindows` whose `utilization` is a number gives one, with that entry's own `resetsAt`, in the list's order;
/// an `allowed` event carries its numbers there only. Then the top-level `utilization` (a warning or a refusal repeats
/// its window there) gives one for `rateLimitType`, only when the list gave none of that name: no window counts twice.
fn rate_limits(info: &Value) -> Vec<AgentEvent> {
    let reading = |window: &str, entry: &Value| {
        entry["utilization"]
            .as_f64()
            .map(|used| AgentEvent::RateLimit {
                window: window.into(),
                used_percent: used * 100.0,
                resets_at: entry["resetsAt"].as_i64().map(ts_to_rfc3339),
            })
    };
    let mut out: Vec<AgentEvent> = info["unifiedWindows"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(window, entry)| reading(window, entry))
        .collect();
    if let Some(window) = info["rateLimitType"].as_str() {
        let listed = out
            .iter()
            .any(|e| matches!(e, AgentEvent::RateLimit { window: w, .. } if w == window));
        if !listed {
            out.extend(reading(window, info));
        }
    }
    out
}

/// S-MD-1: one row per model the CLI runs, keyed by its full id (`resolvedModel`) and named by its version. The aliases
/// that run it (`opus`, `default`) fold into that row, and `default` marks it; `overflow` rows are the older ones.
/// Recorded in `claude-model-controls.jsonl`.
fn catalog(list: &[Value]) -> Vec<AgentModel> {
    let mut rows: Vec<AgentModel> = Vec::new();
    // `default` last: it marks the row its family's alias made instead of making a row of its own.
    let (defaults, others): (Vec<&Value>, Vec<&Value>) =
        list.iter().partition(|m| m["value"] == "default");
    for m in others.into_iter().chain(defaults) {
        let (Some(value), Some(display_name)) = (m["value"].as_str(), m["displayName"].as_str())
        else {
            continue;
        };
        if m["disabled"] == true {
            continue;
        }
        let id = m["resolvedModel"]
            .as_str()
            .filter(|id| !id.is_empty())
            .unwrap_or(value);
        if let Some(row) = rows.iter_mut().find(|row| row.value == id) {
            if value != id {
                row.aliases.push(value.into());
            }
            row.is_default |= value == "default";
            continue;
        }
        let mut supported_efforts: Vec<String> = m["supportedEffortLevels"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).map(Into::into).collect())
            .unwrap_or_default();
        super::sort_efforts(&mut supported_efforts);
        rows.push(AgentModel {
            value: id.into(),
            display_name: version_name(id).unwrap_or_else(|| display_name.into()),
            supports_ultracode: supported_efforts.iter().any(|e| e == "xhigh"),
            supported_efforts,
            default_effort: None,
            is_default: value == "default",
            resolved_model: m["resolvedModel"].as_str().map(Into::into),
            aliases: if value == id {
                vec![]
            } else {
                vec![value.into()]
            },
            older: m["overflow"] == true,
            supports_fast: m["supportsFastMode"] == true,
        });
    }
    rows
}

/// `claude-opus-5-5` is "Opus 5.5", `claude-haiku-4-5-20251001` "Haiku 4.5"; `None` for an id of another shape.
fn version_name(id: &str) -> Option<String> {
    let mut parts = id.strip_prefix("claude-")?.split('-');
    let family = parts
        .next()
        .filter(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_lowercase()))?;
    // the release date (8 digits) is not part of the version
    let version: Vec<&str> = parts.filter(|part| part.len() != 8).collect();
    if version.is_empty()
        || !version
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some(format!(
        "{}{} {}",
        family[..1].to_uppercase(),
        &family[1..],
        version.join(".")
    ))
}

/// S-MD-1: Fast while the chat runs.
fn fast_request(fast: bool) -> Value {
    json!({"subtype":"apply_flag_settings","settings":{"fastMode":fast}})
}

pub fn encode_initialize(request_id: &str) -> String {
    json!({"type":"control_request","request_id":request_id,"request":{"subtype":"initialize"}})
        .to_string()
}

pub fn encode_interrupt(request_id: &str) -> String {
    json!({"type":"control_request","request_id":request_id,"request":{"subtype":"interrupt"}})
        .to_string()
}

/// Asks the CLI to switch mode (S-PM-1); it answers with the mode it took, or an error (`bypass_not_launched`).
pub fn encode_set_permission_mode(request_id: &str, mode: PermissionMode) -> String {
    json!({"type":"control_request","request_id":request_id,"request":{"subtype":"set_permission_mode","mode":mode_name(mode)}})
        .to_string()
}

/// The command line of the CLI. `--allow-dangerously-skip-permissions` only makes bypass possible later: without it the
/// CLI refuses `set_permission_mode bypassPermissions` (`bypass_not_launched`); the mode itself is `--permission-mode`.
/// A team worker (`team_worker`) never gets the flag: nothing can put it in bypass, whatever the lead asks (S-TEAM-5).
fn spawn_args(opts: &SpawnOptions, team_worker: bool) -> Vec<String> {
    let mode = match opts.permission_mode {
        PermissionMode::Ask => "manual",
        other => mode_name(other),
    };
    let mut args: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--permission-mode",
        mode,
        "--allow-dangerously-skip-permissions",
        "--permission-prompt-tool",
        "stdio",
        "--include-partial-messages",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    if team_worker {
        args.retain(|arg| arg != "--allow-dangerously-skip-permissions");
    }
    if let Some(model) = &opts.model {
        args.extend(["--model".into(), model.clone()]);
    }
    if let Some(resume) = &opts.resume_ref {
        args.extend(["--resume".into(), resume.clone()]);
    }
    args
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
        _ => unreachable!("additional decisions need the original permission suggestions"),
    };
    json!({"type":"control_response","response":{"subtype":"success","request_id":request_id,"response":response}}).to_string()
}

/// The questions of an `AskUserQuestion` input (S-CH-11). The CLI lets the user type an answer of their own to each.
fn ask_questions(input: &Value) -> Vec<AskQuestion> {
    let Some(list) = input["questions"].as_array() else {
        return vec![];
    };
    list.iter()
        .filter_map(|q| {
            Some(AskQuestion {
                header: q["header"].as_str().unwrap_or_default().into(),
                question: q["question"].as_str()?.into(),
                options: q["options"]
                    .as_array()
                    .map(|options| {
                        options
                            .iter()
                            .filter_map(|o| {
                                Some(AskOption {
                                    label: o["label"].as_str()?.into(),
                                    description: o["description"]
                                        .as_str()
                                        .unwrap_or_default()
                                        .into(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                multi_select: q["multiSelect"].as_bool().unwrap_or(false),
                allow_other: true,
                secret: false,
            })
        })
        .collect()
}

/// The answer to an `AskUserQuestion`: allowed with the questions plus `answers` (question text -> the labels picked or the
/// text typed, joined by ", " as the CLI's own prompt does), or denied when the user declined (S-CH-11).
pub fn encode_question_answer(
    request_id: &str,
    questions: &[AskQuestion],
    answers: Option<&[Vec<String>]>,
) -> String {
    let response = match answers {
        None => json!({"behavior":"deny","message":"The user declined to answer."}),
        Some(answers) => {
            let asked: Vec<Value> = questions
                .iter()
                .map(|q| json!({"question":q.question,"header":q.header,"multiSelect":q.multi_select,
                    "options":q.options.iter().map(|o| json!({"label":o.label,"description":o.description})).collect::<Vec<_>>()}))
                .collect();
            let given: serde_json::Map<String, Value> = questions
                .iter()
                .zip(answers)
                .map(|(q, a)| (q.question.clone(), json!(a.join(", "))))
                .collect();
            json!({"behavior":"allow","updatedInput":{"questions":asked,"answers":given}})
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
    /// The questions not answered yet, by request id: the answers are keyed by their text.
    asked: std::sync::Arc<std::sync::Mutex<HashMap<String, Vec<AskQuestion>>>>,
    /// Counts our control requests: their ids are `<kind>-<n>`.
    next_request: u64,
    changes: std::sync::Arc<std::sync::Mutex<HashMap<String, Inbound>>>,
    initialized: std::sync::Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    /// Set by the exit callback: a wait for `initialize` ends then (S-RS-6).
    exited: std::sync::Arc<std::sync::atomic::AtomicBool>,
    initial_effort: Option<String>,
    /// Fast as the session started; applied with the effort after initialize (S-MD-1).
    initial_fast: Option<bool>,
    /// The last effort sent was Ultracode: the next one says `ultracode:false` (S-MD-1).
    ultracode: bool,
}

impl ClaudeHandle {
    /// S-MD-1: the flag settings of an effort. Ultracode is xhigh plus `ultracode`; only leaving it says
    /// `ultracode:false`, so a CLI without the key never sees it otherwise.
    fn effort_request(&mut self, effort: Option<&str>) -> Value {
        let ultracode = effort == Some(super::ULTRACODE);
        let mut settings = json!({"effortLevel": if ultracode { Some("xhigh") } else { effort }});
        if ultracode || self.ultracode {
            settings["ultracode"] = json!(ultracode);
        }
        self.ultracode = ultracode;
        json!({"subtype":"apply_flag_settings","settings":settings})
    }

    fn change(&mut self, kind: &str, request: Value, change: Inbound) -> Result<()> {
        let id = self.request_id(kind);
        self.changes.lock().unwrap().insert(id.clone(), change);
        let result = self.process.write_line(
            &json!({"type":"control_request","request_id":id,"request":request}).to_string(),
        );
        if result.is_err() {
            self.changes.lock().unwrap().remove(&id);
        }
        result
    }
    fn request_id(&mut self, kind: &str) -> String {
        self.next_request += 1;
        format!("{kind}-{}", self.next_request)
    }

    pub fn spawn(opts: SpawnOptions, on_inbound: super::InboundFn) -> Result<ClaudeHandle> {
        Self::spawn_with_args(opts, on_inbound, Vec::new(), false)
    }

    pub(crate) fn spawn_with_args(
        opts: SpawnOptions,
        on_inbound: super::InboundFn,
        extra_args: Vec<String>,
        team_worker: bool,
    ) -> Result<ClaudeHandle> {
        use std::sync::{Arc, Mutex};
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = pending.clone();
        let asked = Arc::new(Mutex::new(HashMap::new()));
        let reader_asked = asked.clone();
        let changes = Arc::new(Mutex::new(HashMap::new()));
        let reader_changes = changes.clone();
        let initialized = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let reader_initialized = initialized.clone();
        let exited = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let exit_flag = exited.clone();
        let exit_initialized = initialized.clone();
        let resume_ref = opts.resume_ref.clone();
        let mut state = ClaudeParseState {
            resume_ref: opts.resume_ref.clone(),
            ..Default::default()
        };
        let reader_inbound = on_inbound.clone();
        let mut args = spawn_args(&opts, team_worker);
        args.extend(extra_args);
        let env = opts.env;
        let program = opts
            .program
            .as_deref()
            .unwrap_or_else(|| std::path::Path::new("claude"));
        let program = crate::proc::find_cli(program)?;
        let process = super::process::LineProcess::spawn_with_tail(
            &program,
            &args,
            &opts.cwd,
            &env,
            &opts.env_remove,
            Box::new(move |line| {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if v["type"] == "control_response" {
                        if v["response"]["request_id"] == "init-1"
                            && v["response"]["subtype"] == "success"
                        {
                            *reader_initialized.0.lock().unwrap() = true;
                            reader_initialized.1.notify_all();
                        }
                        if let Some(change) = v["response"]["request_id"]
                            .as_str()
                            .and_then(|id| reader_changes.lock().unwrap().remove(id))
                        {
                            if v["response"]["subtype"] == "success" {
                                reader_inbound(change);
                            } else {
                                reader_inbound(Inbound::Event(AgentEvent::Notice {
                                    text: "notice.model_settings_refused".into(),
                                }));
                            }
                        }
                    }
                    if v["type"] == "control_request" && v["request"]["subtype"] == "can_use_tool" {
                        if let Some(id) = v["request_id"].as_str() {
                            reader_pending
                                .lock()
                                .unwrap()
                                .insert(id.into(), v["request"].clone());
                        }
                    }
                }
                for inbound in parse_line(&line, &mut state) {
                    if let Inbound::QuestionAsk {
                        request_id,
                        questions,
                    } = &inbound
                    {
                        reader_asked
                            .lock()
                            .unwrap()
                            .insert(request_id.clone(), questions.clone());
                    }
                    reader_inbound(inbound);
                }
            }),
            Box::new(move |code, stderr_tail| {
                exit_flag.store(true, std::sync::atomic::Ordering::Release);
                // under the lock, so a wait that checks the flag cannot miss this
                drop(exit_initialized.0.lock().unwrap());
                exit_initialized.1.notify_all();
                for event in exit_events(code, stderr_tail, resume_ref.as_deref()) {
                    on_inbound(Inbound::Event(event));
                }
            }),
        )?;
        process.write_line(&encode_initialize("init-1"))?;
        Ok(Self {
            process,
            pending,
            asked,
            next_request: 0,
            changes,
            initialized,
            exited,
            initial_effort: opts.effort,
            initial_fast: opts.fast,
            ultracode: false,
        })
    }
}

impl super::AgentHandle for ClaudeHandle {
    fn send(&mut self, text: &str, attachments: &[String]) -> Result<()> {
        let effort = self.initial_effort.clone();
        self.restore_settings(effort.as_deref())?;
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
        let id = self.request_id("int");
        self.process.write_line(&encode_interrupt(&id))
    }

    fn set_permission_mode(&mut self, mode: PermissionMode) -> Result<ModeChange> {
        let id = self.request_id(MODE_REQUEST);
        self.process
            .write_line(&encode_set_permission_mode(&id, mode))?;
        Ok(ModeChange::Asked)
    }

    fn answer_permission(&mut self, request_id: &str, decision: &PermissionDecision) -> Result<()> {
        let input = self
            .pending
            .lock()
            .unwrap()
            .get(request_id)
            .cloned()
            .ok_or_else(|| crate::CoreError::NotFound(request_id.into()))?;
        let line = encode_permission_suggested(request_id, decision, &input)?;
        self.process.write_line(&line)?;
        self.pending.lock().unwrap().remove(request_id);
        Ok(())
    }

    fn answer_question(&mut self, request_id: &str, answers: Option<&[Vec<String>]>) -> Result<()> {
        let questions = self
            .asked
            .lock()
            .unwrap()
            .get(request_id)
            .cloned()
            .ok_or_else(|| crate::CoreError::NotFound(request_id.into()))?;
        self.process
            .write_line(&encode_question_answer(request_id, &questions, answers))?;
        self.asked.lock().unwrap().remove(request_id);
        Ok(())
    }

    fn shutdown(&mut self) {
        self.process.kill_tree();
    }

    fn usage(&self) -> Option<crate::proc::JobUsage> {
        self.process.usage()
    }

    fn killer(&self) -> Option<super::process::ProcessKiller> {
        Some(self.process.killer())
    }

    fn set_model_settings(
        &mut self,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<ModeChange> {
        self.change(
            "model",
            json!({"subtype":"set_model","model":model}),
            Inbound::ModelChanged(model),
        )?;
        let request = self.effort_request(effort.as_deref());
        self.change("effort", request, Inbound::EffortChanged(effort))?;
        Ok(ModeChange::Asked)
    }

    fn set_fast(&mut self, fast: bool) -> Result<ModeChange> {
        // the user's choice replaces the one the process started with
        self.initial_fast = None;
        self.change("fast", fast_request(fast), Inbound::FastChanged(fast))?;
        Ok(ModeChange::Asked)
    }

    fn restore_settings(&mut self, effort: Option<&str>) -> Result<()> {
        if self.initial_effort.is_none() && self.initial_fast.is_none() {
            return Ok(());
        }
        let exited = &self.exited;
        let (ready, _) = self
            .initialized
            .1
            .wait_timeout_while(
                self.initialized.0.lock().unwrap(),
                std::time::Duration::from_secs(30),
                |ready| !*ready && !exited.load(std::sync::atomic::Ordering::Acquire),
            )
            .unwrap();
        if !*ready {
            return Err(crate::CoreError::Process(
                if exited.load(std::sync::atomic::Ordering::Acquire) {
                    "Claude exited before it initialized"
                } else {
                    "Claude did not initialize"
                }
                .into(),
            ));
        }
        drop(ready);
        if self.initial_effort.is_some() {
            if let Some(effort) = effort {
                let request = self.effort_request(Some(effort));
                self.change(
                    "effort",
                    request,
                    Inbound::EffortChanged(Some(effort.into())),
                )?;
            }
            self.initial_effort = None;
        }
        if let Some(fast) = self.initial_fast {
            self.change("fast", fast_request(fast), Inbound::FastChanged(fast))?;
            self.initial_fast = None;
        }
        Ok(())
    }

    fn request_context(&mut self) -> Result<()> {
        let id = self.request_id("context");
        self.process.write_line(&json!({"type":"control_request","request_id":id,"request":{"subtype":"get_context_usage"}}).to_string())
    }

    fn compact(&mut self) -> Result<()> {
        self.send("/compact", &[])
    }
}

/// S-PM-4: echo only the suggestions that arrived with this specific request.
pub fn encode_permission_suggested(
    request_id: &str,
    decision: &PermissionDecision,
    request: &Value,
) -> Result<String> {
    match decision {
        PermissionDecision::Allow | PermissionDecision::Deny { .. } => Ok(encode_permission(request_id, decision, &request["input"])),
        PermissionDecision::AllowAlways if request["permission_suggestions"].as_array().is_some_and(|s| !s.is_empty()) => {
            Ok(json!({"type":"control_response","response":{"subtype":"success","request_id":request_id,"response":{
                "behavior":"allow","updatedInput":request["input"],"updatedPermissions":request["permission_suggestions"]
            }}}).to_string())
        }
        _ => Err(crate::CoreError::Invalid("This permission decision was not offered".into())),
    }
}

#[cfg(test)]
mod tests {
    // S-VI-15, S-CH-12
    mod claude_task_metadata {
        use super::super::*;

        fn events(frames: &[Value]) -> Vec<Value> {
            let mut state = Default::default();
            frames
                .iter()
                .flat_map(|frame| parse_line(&frame.to_string(), &mut state))
                .filter_map(|item| match item {
                    Inbound::Event(event) => Some(serde_json::to_value(event).unwrap()),
                    _ => None,
                })
                .collect()
        }

        fn start() -> Value {
            json!({"type":"system", "subtype":"task_started", "tool_use_id":"agent",
                "task_type":"local_agent", "description":"Read source", "subagent_type":"Explore"})
        }

        #[test]
        fn claude_task_progress_maps_usage_and_last_tool() {
            let usage = json!({"total_tokens":68300,"tool_uses":4,"duration_ms":31000});
            let parsed = events(&[
                start(),
                json!({"type":"system","subtype":"task_progress",
                "tool_use_id":"agent","description":"Reading", "usage":usage,"last_tool_name":"Read"}),
            ]);
            let progress = parsed
                .iter()
                .find(|event| event["type"] == "task_progress")
                .unwrap();
            assert_eq!(progress["usage"], usage);
            assert_eq!(progress["last_tool"], "Read");
        }

        #[test]
        fn claude_task_notification_maps_usage() {
            let usage = json!({"total_tokens":237700,"tool_uses":8,"duration_ms":45000});
            let parsed = events(&[
                start(),
                json!({"type":"system","subtype":"task_notification",
                "tool_use_id":"agent","status":"completed","summary":"Done","usage":usage}),
            ]);
            let finished = parsed
                .iter()
                .find(|event| event["type"] == "task_finished")
                .unwrap();
            assert_eq!(finished["usage"], usage);
        }

        #[test]
        fn claude_subagent_step_carries_model() {
            let parsed = events(&[json!({"type":"assistant","parent_tool_use_id":"agent",
                "message":{"id":"m","model":"claude-haiku-5-5","content":[
                    {"type":"tool_use","id":"read","name":"Read","input":{"file_path":"a.rs"}},
                    {"type":"text","text":"Found it"}]}})]);
            assert_eq!(parsed.len(), 2);
            for step in parsed {
                assert_eq!(step["type"], "task_step");
                assert_eq!(step["model"], "claude-haiku-5-5");
            }
        }

        #[test]
        fn old_task_rows_without_usage_still_load() {
            for (row, fields) in [
                (
                    json!({"type":"task_progress","id":"a","description":"Reading"}),
                    vec!["usage", "last_tool"],
                ),
                (
                    json!({"type":"task_finished","id":"a","status":"completed","summary":null}),
                    vec!["usage"],
                ),
                (
                    json!({"type":"task_step","task_id":"a","id":"s","tool":null,"text":"Done","ok":null}),
                    vec!["model"],
                ),
            ] {
                let event: AgentEvent = serde_json::from_value(row.clone()).unwrap();
                let serialized = serde_json::to_value(event).unwrap();
                for (key, value) in row.as_object().unwrap() {
                    assert_eq!(&serialized[key], value, "old field {key} changed");
                }
                for field in fields {
                    assert_eq!(
                        serialized.get(field),
                        Some(&Value::Null),
                        "missing optional {field}"
                    );
                }
            }
        }
    }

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

    // S-TEAM-2
    #[test]
    fn subagent_frames_become_task_steps() {
        let mut st = Default::default();
        let all: Vec<_> = include_str!("../../../../fixtures/protocol/claude-subagent.jsonl")
            .lines()
            .flat_map(|line| parse_line(line, &mut st))
            .collect();
        let events: Vec<Value> = all
            .iter()
            .filter_map(|item| match item {
                Inbound::Event(event) => Some(serde_json::to_value(event).unwrap()),
                _ => None,
            })
            .collect();
        let steps: Vec<_> = events.iter().filter(|e| e["type"] == "task_step").collect();
        assert_eq!(steps.len(), 2);
        assert_eq!(
            steps[0],
            &json!({
                "type":"task_step", "task_id":"toolu_019uNLTzhE7DrZhsZgQxouHY",
                "id":"toolu_01Wkp5GvJcVGFrfmGPEb34HV", "tool":"Bash", "text":"ls -la", "ok":null,
                "model":"claude-haiku-5-5"
            })
        );
        assert_eq!(steps[1]["task_id"], steps[0]["task_id"]);
        assert_eq!(steps[1]["id"], steps[0]["id"]);
        assert_eq!(steps[1]["tool"], Value::Null);
        assert_eq!(steps[1]["ok"], true);
        assert!(steps[1]["text"].as_str().unwrap().starts_with("total 77"));
        assert_eq!(steps[1]["text"].as_str().unwrap().chars().count(), 200);
        assert!(!events.iter().any(|e| e["type"] == "user_message"));
    }

    // S-TEAM-2
    #[test]
    fn subagent_steps_summarize_inputs_and_cap_results() {
        let long = "đ".repeat(201);
        for (input, expected) in [
            (
                json!({"command":long, "file_path":"ignored"}),
                "đ".repeat(200),
            ),
            (json!({"file_path":"test.txt"}), "test.txt".into()),
            (json!({"pattern":"TODO"}), r#"{"pattern":"TODO"}"#.into()),
        ] {
            let frame = json!({"type":"assistant", "parent_tool_use_id":"parent",
                "message":{"id":"m","content":[{"type":"tool_use","id":"t","name":"Read","input":input}]}});
            let parsed = parse_line(&frame.to_string(), &mut Default::default());
            assert_eq!(parsed.len(), 1);
            let Inbound::Event(event) = &parsed[0] else {
                panic!("expected event")
            };
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                json!({"type":"task_step",
                "task_id":"parent","id":"t","tool":"Read","text":expected,"ok":null,"model":null})
            );
        }
        for content in [json!(long), json!([{"type":"text","text":long}])] {
            let frame = json!({"type":"user", "parent_tool_use_id":"parent", "message":{"content":[
                {"type":"tool_result","tool_use_id":"t","content":content,"is_error":true},
                {"type":"text","text":"prompt"}]}});
            let parsed = parse_line(&frame.to_string(), &mut Default::default());
            assert_eq!(parsed.len(), 1);
            let Inbound::Event(event) = &parsed[0] else {
                panic!("expected event")
            };
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                json!({"type":"task_step",
                "task_id":"parent","id":"t","tool":null,"text":"đ".repeat(200),"ok":false,"model":null})
            );
        }
    }

    // S-TEAM-2
    #[test]
    fn subagent_text_keeps_block_ids_across_frames_and_drops_thinking() {
        let mut st = Default::default();
        for (content, id, text) in [
            (
                json!([{"type":"thinking"}, {"type":"text","text":"hello"}]),
                "m:1",
                "hello".to_owned(),
            ),
            (
                json!([{"type":"text","text":"đ".repeat(201)}]),
                "m:2",
                "đ".repeat(201),
            ),
        ] {
            let frame = json!({"type":"assistant","parent_tool_use_id":"parent",
                "message":{"id":"m","content":content}});
            let parsed = parse_line(&frame.to_string(), &mut st);
            assert_eq!(parsed.len(), 1);
            let Inbound::Event(event) = &parsed[0] else {
                panic!("expected event")
            };
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                json!({"type":"task_step",
                "task_id":"parent","id":id,"tool":null,"text":text,"ok":null,"model":null})
            );
        }
    }

    // S-CH-12
    #[test]
    fn claude_subagent_replay_keeps_the_parent_tool_and_reports_task_activity() {
        const ID: &str = "toolu_019uNLTzhE7DrZhsZgQxouHY";
        let raw = include_str!("../../../../fixtures/protocol/claude-subagent.jsonl");
        let mut st = Default::default();
        let mut events = Vec::new();
        for line in raw.lines() {
            let frame: Value = serde_json::from_str(line).unwrap();
            let parsed = parse_line(line, &mut st);
            if frame["parent_tool_use_id"] == ID {
                assert!(
                    parsed
                        .iter()
                        .all(|item| matches!(item, Inbound::Event(event)
                        if serde_json::to_value(event).unwrap()["type"] == "task_step")),
                    "inner {} leaked: {parsed:?}",
                    frame["type"]
                );
            }
            events.extend(parsed.into_iter().filter_map(|item| match item {
                Inbound::Event(event) => Some(serde_json::to_value(event).unwrap()),
                _ => None,
            }));
        }
        let of_type = |kind: &str| {
            events
                .iter()
                .filter(|e| e["type"] == kind)
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(
            of_type("task_started"),
            [serde_json::json!({
                "type":"task_started", "id":ID, "description":"Compute product and list folder files",
                "agent_type":"general-purpose", "background":false
            })]
        );
        let progress = of_type("task_progress");
        assert!(progress.contains(&serde_json::json!({
            "type":"task_progress", "id":ID, "description":"Running List files in current working directory",
            "usage":{"total_tokens":29317,"tool_uses":1,"duration_ms":2698}, "last_tool":"Bash"
        })));
        assert!(progress.iter().all(|e| e["id"] == ID));
        let finished = of_type("task_finished");
        assert_eq!(finished.len(), 1);
        assert_eq!(finished[0]["id"], ID);
        assert_eq!(finished[0]["status"], "completed");
        assert!(finished[0]["summary"].as_str().unwrap().contains("**391**"));
        let tools = of_type("tool_started");
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], "Agent");
        assert_eq!(tools[0]["id"], ID);
        let results = of_type("tool_finished");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["id"], ID);
        assert_eq!(results[0]["ok"], true);
        let text = of_type("assistant_text");
        assert_eq!(text.len(), 1);
        assert_eq!(
            text[0]["text"],
            "17 × 23 = 391, and the folder holds `.git/`, `claude-task.jsonl`, and `err.txt`."
        );
    }

    // S-CH-12
    #[test]
    fn claude_task_notifications_map_status_and_require_a_tool_use_id() {
        use serde_json::json;
        let mut st = Default::default();
        for (status, expected) in [
            ("failed", "failed"),
            ("stopped", "stopped"),
            ("weird", "failed"),
        ] {
            let started = json!({"type":"system", "subtype":"task_started", "tool_use_id":"tool", "task_type":"local_agent"});
            parse_line(&started.to_string(), &mut st);
            let frame = json!({
                "type":"system", "subtype":"task_notification", "tool_use_id":"tool", "status":status
            });
            let parsed = parse_line(&frame.to_string(), &mut st);
            let [Inbound::Event(event)] = parsed.as_slice() else {
                panic!("expected one task notification event, got {parsed:?}");
            };
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                json!({
                    "type":"task_finished", "id":"tool", "status":expected, "summary":null,"usage":null
                })
            );
        }
        for subtype in ["task_started", "task_progress", "task_notification"] {
            let frame = json!({"type":"system", "subtype":subtype, "task_id":"task"});
            assert!(parse_line(&frame.to_string(), &mut st).is_empty());
        }
        let update = r#"{"type":"system","subtype":"task_updated","tool_use_id":"tool","patch":{"status":"completed"}}"#;
        assert!(parse_line(update, &mut st).is_empty());
    }

    // S-CH-12
    #[test]
    fn claude_hides_inner_content_but_keeps_parent_text_and_permission_requests() {
        use serde_json::json;
        let mut st = Default::default();
        let mut assistant = json!({"type":"assistant","parent_tool_use_id":"agent-tool",
            "message":{"id":"m","content":[{"type":"text","text":"hello"},{"type":"thinking"},
                {"type":"tool_use","id":"t","name":"Write","input":{"file_path":"test.txt"}}]}});
        let inner = parse_line(&assistant.to_string(), &mut st);
        let inner: Vec<_> = inner
            .into_iter()
            .map(|item| match item {
                Inbound::Event(event) => serde_json::to_value(event).unwrap(),
                _ => panic!("expected task step"),
            })
            .collect();
        assert_eq!(
            inner,
            vec![
                json!({"type":"task_step","task_id":"agent-tool","id":"m:0","tool":null,"text":"hello","ok":null,"model":null}),
                json!({"type":"task_step","task_id":"agent-tool","id":"t","tool":"Write","text":"test.txt","ok":null,"model":null}),
            ]
        );
        // Check null/empty parents independently of the inner message's block counter.
        let mut st = Default::default();
        let permission = r#"{"type":"control_request","parent_tool_use_id":"agent-tool","request_id":"r","request":{"subtype":"can_use_tool","tool_name":"Write","input":{}}}"#;
        assert!(matches!(
            parse_line(permission, &mut st).as_slice(),
            [Inbound::PermissionAsk { request_id, tool, .. }] if request_id == "r" && tool == "Write"
        ));
        assistant["parent_tool_use_id"] = Value::Null;
        assert!(matches!(
            parse_line(&assistant.to_string(), &mut st).as_slice(),
            [
                Inbound::Event(AgentEvent::AssistantText { id, text }),
                Inbound::Event(AgentEvent::Thinking { .. }),
                Inbound::Event(AgentEvent::ToolStarted { .. })
            ] if id == "m:0" && text == "hello"
        ));
        assistant["parent_tool_use_id"] = json!("");
        assert_eq!(parse_line(&assistant.to_string(), &mut st).len(), 3);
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
    // S-CH-12: a shell the agent left running in the background is a task too (no agent type).
    #[test]
    fn a_background_shell_is_a_task_without_agent_type() {
        let mut st = Default::default();
        let line = r#"{"type":"system","subtype":"task_started","tool_use_id":"sh","description":"npm run dev","task_type":"local_bash","is_backgrounded":true}"#;
        assert!(matches!(
            parse_line(line, &mut st).as_slice(),
            [Inbound::Event(AgentEvent::TaskStarted { id, agent_type: None, background: true, .. })] if id == "sh"
        ));
    }
    // S-CH-12: a stopped shell tool also gets a task_notification; only a started subagent is a task.
    #[test]
    fn replay_interrupt_has_no_task_events_for_a_plain_tool() {
        assert!(!replay("claude-interrupt.jsonl").iter().any(|i| matches!(
            i,
            Inbound::Event(
                AgentEvent::TaskStarted { .. }
                    | AgentEvent::TaskProgress { .. }
                    | AgentEvent::TaskFinished { .. }
            )
        )));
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
        codex,
        event::{AgentEvent, AskOption, AskQuestion, PermissionDecision},
        fixtures::{
            cli_to_host, host_to_cli, kind_name, CLAUDE_LIMIT_MODEL, CLAUDE_LIMIT_REJECTED,
            CODEX_LIMIT_MODEL, CODEX_LIMIT_REACHED,
        },
        Attachment, Inbound,
    };
    use crate::model::{AgentCommand, PermissionMode};
    use serde_json::{json, Value};
    fn ev(lines: &[String], i: usize, st: &mut ClaudeParseState) -> Vec<Inbound> {
        parse_line(&lines[i], st)
    }

    // S-CH-13
    #[test]
    fn claude_edit_write_multiedit_notebook_report_file_changed() {
        let lines = cli_to_host(crate::agents::fixtures::CLAUDE_EDIT);
        let mut st = ClaudeParseState::default();
        let expected = [
            (
                "edit",
                r"C:\work\edit.txt",
                "modify",
                Some("@@ -1,1 +1,1 @@\n-old\n+new"),
            ),
            ("write", r"C:\work\write.txt", "add", None),
            (
                "multi",
                r"C:\work\multi.txt",
                "modify",
                Some("@@ -1,1 +1,1 @@\n-a\n+b\n@@ -10,1 +10,1 @@\n-c\n+d"),
            ),
            ("notebook", r"C:\work\analysis.ipynb", "modify", None),
        ];
        assert_eq!(lines.len(), 2 * expected.len());
        for (pair, (id, path, kind, diff)) in lines.chunks_exact(2).zip(expected) {
            parse_line(&pair[0], &mut st);
            let events = parse_line(&pair[1], &mut st);
            assert!(
                matches!(events.first(), Some(Inbound::Event(AgentEvent::ToolFinished {
                id: finished, ok: true, ..
            })) if finished == id)
            );
            assert_eq!(
                events.get(1),
                Some(&Inbound::Event(AgentEvent::FileChanged {
                    id: format!("{id}:0"),
                    path: path.into(),
                    kind: kind.into(),
                    diff: diff.map(str::to_owned),
                })),
                "{id}: FileChanged must immediately follow ToolFinished"
            );
            assert_eq!(events.len(), 2);
        }
    }

    // S-CH-13
    #[test]
    fn claude_failed_or_denied_edit_reports_nothing() {
        let lines = cli_to_host(crate::agents::fixtures::CLAUDE_EDIT);
        let original: Value = serde_json::from_str(&lines[1]).unwrap();
        let mut failure = original.clone();
        failure["message"]["content"][0]["is_error"] = json!(true);
        let mut denial = original.clone();
        denial["tool_use_result"] = json!("User rejected tool use");
        let mut ambiguous = original.clone();
        ambiguous["message"]["content"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"tool_result","tool_use_id":"unknown"}));
        for (result, kinds) in [
            (failure, &["tool_finished"][..]),
            (denial, &["tool_finished"][..]),
            (ambiguous, &["tool_finished", "tool_finished"][..]),
        ] {
            let mut st = ClaudeParseState::default();
            parse_line(&lines[0], &mut st);
            let events = parse_line(&result.to_string(), &mut st);
            assert_eq!(events.iter().map(kind_name).collect::<Vec<_>>(), kinds);
            let repeated = parse_line(&original.to_string(), &mut st);
            assert_eq!(
                repeated.iter().map(kind_name).collect::<Vec<_>>(),
                ["tool_finished"]
            );
        }
    }

    // S-CH-13
    #[test]
    fn claude_write_outside_cwd_still_reported() {
        let lines = cli_to_host(crate::agents::fixtures::CLAUDE_EDIT);
        let path = r"C:\other\write.txt";
        let mut start: Value = serde_json::from_str(&lines[2]).unwrap();
        start["message"]["content"][0]["input"]["file_path"] = json!(path);
        let mut result: Value = serde_json::from_str(&lines[3]).unwrap();
        result["tool_use_result"]["filePath"] = json!(path);
        let mut st = ClaudeParseState::default();
        parse_line(
            r#"{"type":"system","subtype":"init","cwd":"C:\\work"}"#,
            &mut st,
        );
        parse_line(&start.to_string(), &mut st);
        assert!(
            parse_line(&result.to_string(), &mut st).contains(&Inbound::Event(
                AgentEvent::FileChanged {
                    id: "write:0".into(),
                    path: path.into(),
                    kind: "add".into(),
                    diff: None
                },
            )),
            "a successful Write outside cwd must be reported"
        );
    }

    // S-CH-13
    #[test]
    fn structured_patch_renders_unified_diff() {
        let result = json!({
            "filePath": "demo.txt",
            "structuredPatch": [
                {"oldStart": 0, "oldLines": 0, "newStart": 1, "newLines": 2, "lines": ["+first", "+second"]},
                {"oldStart": 8, "oldLines": 2, "newStart": 10, "newLines": 1, "lines": [" keep", "-drop", "\\ No newline at end of file"]}
            ]
        });
        assert_eq!(
            file_changes("Edit", "demo", &result),
            [AgentEvent::FileChanged {
                id: "demo:0".into(),
                path: "demo.txt".into(),
                kind: "modify".into(),
                diff: Some("@@ -0,0 +1,2 @@\n+first\n+second\n@@ -8,2 +10,1 @@\n keep\n-drop\n\\ No newline at end of file".into()),
            }],
            "Claude patches must preserve hunk headers and signed lines"
        );
    }
    // cli_to_host() keeps only cli->host rows: index 0 = file row 2 (control_response) … index 10 = file row 13 (result); 11 rows in total
    #[test]
    fn init_emits_session_started() {
        let l = cli_to_host("claude-stream-json-permission.jsonl");
        let mut st = Default::default();
        assert!(ev(&l, 0, &mut st).is_empty()); // control_response ack ignored
        assert_eq!(
            ev(&l, 1, &mut st),
            vec![
                Inbound::Event(AgentEvent::SessionStarted {
                    agent_ref: "71d3acf6-6e2e-4c8a-96a6-a90e239fcd4b".into(),
                    model: Some("claude-haiku-5-5".into()),
                    run_id: None,
                }),
                // S-PM-1: the init line tells the mode the CLI is in
                Inbound::Mode(PermissionMode::Ask)
            ]
        );
    }
    #[test]
    fn tool_use_then_permission_then_result() {
        let l = cli_to_host("claude-stream-json-permission.jsonl");
        let mut st = Default::default();
        // the mode the CLI reports is checked on its own (S-PM-1); this is the flow of a tool use
        let all: Vec<Inbound> = l
            .iter()
            .flat_map(|x| parse_line(x, &mut st))
            .filter(|i| !matches!(i, Inbound::Mode(_)))
            .collect();
        let kinds: Vec<&str> = all.iter().map(kind_name).collect(); // kind_name: test helper → snake_case variant name, "permission_ask" for PermissionAsk
        assert_eq!(
            kinds,
            [
                "session_started",
                "tool_started",
                "rate_limit",
                "permission_ask",
                "tool_finished",
                "file_changed",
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
                ..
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
        assert_eq!(
            all[5],
            Inbound::Event(AgentEvent::FileChanged {
                id: "toolu_019aB53i9BacAtZmbRrkhrEh:0".into(),
                path: r"C:\work\hello.txt".into(),
                kind: "add".into(),
                diff: None,
            })
        );
        assert!(
            matches!(&all[6], Inbound::Event(AgentEvent::Thinking { id, summary: None }) if id == "msg_011Ch6jDFDpSPYyS3QXzTEHi:0")
        );
        assert!(
            matches!(&all[7], Inbound::Event(AgentEvent::AssistantText { id, text }) if id == "msg_011Ch6jDFDpSPYyS3QXzTEHi:1" && text.starts_with("Created `hello.txt`"))
        );
        assert_eq!(
            all[8],
            Inbound::Event(AgentEvent::TurnCompleted {
                duration_ms: Some(6083),
                input_tokens: Some(76_641),
                output_tokens: Some(260),
                cost_usd: Some(0.00840861)
            })
        );
    }
    // S-TEAM-11
    #[test]
    fn claude_turn_counts_cache_tokens() {
        for (usage, expected) in [
            (
                json!({"input_tokens": 10, "cache_creation_input_tokens": 200, "cache_read_input_tokens": 3000}),
                3210,
            ),
            (json!({"cache_read_input_tokens": 3000}), 3000),
            (json!({"cache_creation_input_tokens": 0}), 0),
            (
                json!({"input_tokens": u64::MAX, "cache_creation_input_tokens": 1, "cache_read_input_tokens": 1}),
                u64::MAX,
            ),
        ] {
            let line = json!({"type": "result", "usage": usage}).to_string();
            let out = parse_line(&line, &mut Default::default());
            assert_eq!(
                out,
                vec![Inbound::Event(AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: Some(expected),
                    output_tokens: None,
                    cost_usd: None,
                })],
                "usage: {usage}"
            );
        }
    }

    // S-TEAM-11
    #[test]
    fn claude_usage_absent_is_none() {
        for line in [r#"{"type":"result"}"#, r#"{"type":"result","usage":{}}"#] {
            assert_eq!(
                parse_line(line, &mut Default::default()),
                vec![Inbound::Event(AgentEvent::TurnCompleted {
                    duration_ms: None,
                    input_tokens: None,
                    output_tokens: None,
                    cost_usd: None,
                })],
                "{line}"
            );
        }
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
    // C5: an error without text from the CLI carries a key the UI translates, never an English sentence of ours.
    #[test]
    fn error_result_without_text_carries_a_notice_key() {
        let out = parse_line(
            r#"{"type":"result","is_error":true,"duration_ms":1}"#,
            &mut Default::default(),
        );
        assert!(
            matches!(out.last(), Some(Inbound::Event(AgentEvent::Error { message })) if message == "notice.agent_error"),
            "{out:?}"
        );
    }

    // S-CH-19: only the whole line that names the resumed conversation is the refusal. Anything looser would forget a
    // conversation that still exists.
    #[test]
    fn claude_missing_conversation_line_is_exact() {
        let line = "No conversation found with session ID: abc";
        assert!(missing_conversation(line, "abc"));
        assert!(missing_conversation(
            &format!("warning: a plugin did not load\r\n{line}\r\n"),
            "abc"
        ));
        assert!(missing_conversation(&format!("{line}  \n"), "abc"));
        for (text, id) in [
            (line, "abd"),
            (line, "ab"),
            ("No conversation found with session ID: abcd", "abc"),
            ("Error: No conversation found with session ID: abc", "abc"),
            (
                "No conversation found with session ID: abc (retrying)",
                "abc",
            ),
            ("Invalid API key · Please run /login", "abc"),
            ("", "abc"),
        ] {
            assert!(!missing_conversation(text, id), "{text:?} for {id:?}");
        }
    }

    // S-CH-19 (CEO decision 2): Claude may name the missing conversation in a startup `result`'s `errors` instead of on
    // stderr. Only before any `init`, only for the conversation this run resumes, and only with the exact line.
    #[test]
    fn claude_startup_result_naming_the_missing_conversation_is_not_an_error() {
        let result = |error: &str| {
            json!({"type":"result","is_error":true,"duration_ms":0,"errors":[error]}).to_string()
        };
        let resuming = |id: Option<&str>| ClaudeParseState {
            resume_ref: id.map(Into::into),
            ..Default::default()
        };
        let errors = |out: &[Inbound]| {
            out.iter()
                .filter(|i| matches!(i, Inbound::Event(AgentEvent::Error { .. })))
                .count()
        };
        let missing = |out: &[Inbound]| {
            out.iter()
                .filter_map(|i| match i {
                    Inbound::Event(AgentEvent::ConversationMissing { agent_ref }) => {
                        Some(agent_ref.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let out = parse_line(
            &result("No conversation found with session ID: abc"),
            &mut resuming(Some("abc")),
        );
        assert_eq!(missing(&out), ["abc"], "{out:?}");
        assert_eq!(errors(&out), 0, "{out:?}");
        // the queue is held before the turn's end could send it (S-CH-20)
        assert!(out.contains(&Inbound::TurnFailed), "{out:?}");

        // Another id, another error, no resume, or a conversation that started: an Error as before.
        let mut started = resuming(Some("abc"));
        parse_line(
            r#"{"type":"system","subtype":"init","session_id":"abc"}"#,
            &mut started,
        );
        for (error, mut st) in [
            (
                "No conversation found with session ID: abd",
                resuming(Some("abc")),
            ),
            ("Invalid API key · Please run /login", resuming(Some("abc"))),
            ("No conversation found with session ID: abc", resuming(None)),
            ("No conversation found with session ID: abc", started),
        ] {
            let out = parse_line(&result(error), &mut st);
            assert!(missing(&out).is_empty(), "{error}: {out:?}");
            assert_eq!(errors(&out), 1, "{error}: {out:?}");
        }
    }

    // S-CH-19, S-CH-8: a failed exit whose stderr names the resumed conversation adds `ConversationMissing` before the
    // `Exited`. A clean exit, another id, other words or a run that resumed nothing name nothing.
    #[test]
    fn claude_exit_names_only_the_resumed_conversation() {
        let words = "No conversation found with session ID: abc";
        let exited = |code: Option<i32>, tail: Option<&str>| AgentEvent::Exited {
            code,
            run_id: None,
            stderr_tail: tail.map(Into::into),
        };
        assert_eq!(
            exit_events(Some(1), Some(words.into()), Some("abc")),
            [
                AgentEvent::ConversationMissing {
                    agent_ref: "abc".into()
                },
                exited(Some(1), Some(words)),
            ]
        );
        for (code, tail, resume, expected) in [
            (Some(0), Some(words), Some("abc"), exited(Some(0), None)),
            (
                Some(1),
                Some(words),
                Some("abd"),
                exited(Some(1), Some(words)),
            ),
            (Some(1), Some(words), None, exited(Some(1), Some(words))),
            (
                Some(1),
                Some("Invalid API key"),
                Some("abc"),
                exited(Some(1), Some("Invalid API key")),
            ),
            (Some(1), None, Some("abc"), exited(Some(1), None)),
        ] {
            assert_eq!(
                exit_events(code, tail.map(Into::into), resume),
                [expected],
                "{code:?} {tail:?} {resume:?}"
            );
        }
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
        std::fs::write(&png, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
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
            json!({"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgoAAAANSUhEUg=="}})
        );
        assert!(Attachment::from_path("C:/missing.png").is_err());
    }

    fn colour_question() -> Vec<AskQuestion> {
        let option = |label: &str, description: &str| AskOption {
            label: label.into(),
            description: description.into(),
        };
        vec![AskQuestion {
            header: "Colour".into(),
            question: "Which colour do you prefer?".into(),
            options: vec![
                option("Red", "Choose red"),
                option("Green", "Choose green"),
                option("Blue", "Choose blue"),
            ],
            multi_select: false,
            allow_other: true,
            secret: false,
        }]
    }
    // S-CH-11
    #[test]
    fn ask_user_question_becomes_a_question_and_not_a_permission() {
        let all = replay("claude-question.jsonl");
        assert!(
            all.iter()
                .all(|i| !matches!(i, Inbound::PermissionAsk { .. })),
            "the question must not also be a permission card: {all:?}"
        );
        let asked: Vec<_> = all
            .iter()
            .filter_map(|i| match i {
                Inbound::QuestionAsk {
                    request_id,
                    questions,
                } => Some((request_id.as_str(), questions)),
                _ => None,
            })
            .collect();
        assert_eq!(asked.len(), 1, "{all:?}");
        assert!(!asked[0].0.is_empty());
        assert_eq!(asked[0].1, &colour_question());
    }
    // S-CH-11
    #[test]
    fn the_answer_is_what_the_recording_sent() {
        let ask: Value = cli_to_host("claude-question.jsonl")
            .iter()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .find(|v| v["request"]["tool_name"] == "AskUserQuestion")
            .expect("the recording holds the request");
        let sent = host_to_cli("claude-question.jsonl")
            .into_iter()
            .find(|v| v["type"] == "control_response")
            .expect("and the answer");
        let encoded = encode_question_answer(
            ask["request_id"].as_str().unwrap(),
            &ask_questions(&ask["request"]["input"]),
            Some(&[vec!["Red".into()]]),
        );
        assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), sent);
    }
    // S-CH-11
    #[test]
    fn several_questions_and_picks_are_joined_as_the_cli_reads_them() {
        let input = json!({"questions":[
            {"question":"Which toppings?","header":"Toppings","multiSelect":true,"options":[{"label":"Cheese","description":"c"},{"label":"Ham","description":"h"}]},
            {"question":"Which size?","header":"Size","multiSelect":false,"options":[{"label":"Small","description":"s"}]}]});
        let questions = ask_questions(&input);
        assert_eq!(questions.len(), 2);
        assert!(questions[0].multi_select && !questions[1].multi_select);
        let answers = vec![
            vec!["Cheese".to_string(), "Ham".to_string()],
            vec!["Purple, typed by the user".to_string()],
        ];
        let sent: Value =
            serde_json::from_str(&encode_question_answer("r1", &questions, Some(&answers)))
                .unwrap();
        assert_eq!(sent["response"]["request_id"], "r1");
        let reply = &sent["response"]["response"];
        assert_eq!(reply["behavior"], "allow");
        assert_eq!(reply["updatedInput"]["questions"], input["questions"]);
        assert_eq!(
            reply["updatedInput"]["answers"],
            json!({"Which toppings?":"Cheese, Ham","Which size?":"Purple, typed by the user"})
        );
    }
    // S-CH-11
    #[test]
    fn refusing_a_question_is_a_deny_the_agent_can_read() {
        let sent: Value =
            serde_json::from_str(&encode_question_answer("r1", &colour_question(), None)).unwrap();
        assert_eq!(
            sent["response"]["response"],
            json!({"behavior":"deny","message":"The user declined to answer."})
        );
    }
    // S-CH-11
    #[test]
    fn exit_plan_mode_asks_with_the_plan_in_its_input() {
        let plan = replay("claude-plan.jsonl")
            .into_iter()
            .find_map(|i| match i {
                Inbound::PermissionAsk { tool, input, .. } if tool == "ExitPlanMode" => Some(input),
                _ => None,
            })
            .expect("the plan is put to the user as a permission");
        assert_eq!(
            plan["plan"],
            "Create plan.txt in the working directory with the content \"ok\" using the Write tool.
"
        );
        assert!(plan["planFilePath"].as_str().unwrap().ends_with(".md"));
    }
    fn spawn_options(mode: PermissionMode) -> crate::agents::SpawnOptions {
        crate::agents::SpawnOptions {
            session_id: "s".into(),
            cwd: ".".into(),
            resume_ref: None,
            model: None,
            effort: None,
            fast: None,
            program: None,
            env: vec![],
            env_remove: Vec::new(),
            permission_mode: mode,
        }
    }
    fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    }
    // S-PM-1
    #[test]
    fn the_spawn_line_carries_the_mode_and_always_allows_bypass() {
        for (mode, flag) in [
            (PermissionMode::Ask, "manual"),
            (PermissionMode::AcceptEdits, "acceptEdits"),
            (PermissionMode::Plan, "plan"),
            (PermissionMode::Bypass, "bypassPermissions"),
        ] {
            let args = spawn_args(&spawn_options(mode), false);
            assert_eq!(value_of(&args, "--permission-mode"), Some(flag), "{mode:?}");
            // without this flag the CLI refuses to switch to bypass later (error bypass_not_launched)
            assert!(
                args.iter()
                    .any(|a| a == "--allow-dangerously-skip-permissions"),
                "{mode:?}: {args:?}"
            );
        }
    }
    // S-TEAM-5
    #[test]
    fn a_team_worker_never_gets_the_bypass_flag_and_keeps_every_other_argument() {
        for mode in [
            PermissionMode::Ask,
            PermissionMode::AcceptEdits,
            PermissionMode::Plan,
        ] {
            let options = spawn_options(mode);
            let worker = spawn_args(&options, true);
            assert!(!worker
                .iter()
                .any(|a| a == "--allow-dangerously-skip-permissions"));
            let mut rest = spawn_args(&options, false);
            rest.retain(|a| a != "--allow-dangerously-skip-permissions");
            assert_eq!(worker, rest, "{mode:?}");
        }
    }
    // S-PM-1
    #[test]
    fn set_permission_mode_is_what_the_recording_sent() {
        let sent: Vec<Value> = host_to_cli("claude-mode.jsonl")
            .into_iter()
            .filter(|m| m["request"]["subtype"] == "set_permission_mode")
            .collect();
        assert_eq!(sent.len(), 3);
        for (recorded, mode) in sent.iter().zip([
            PermissionMode::AcceptEdits,
            PermissionMode::Ask,
            PermissionMode::Bypass,
        ]) {
            let mine: Value = serde_json::from_str(&encode_set_permission_mode(
                recorded["request_id"].as_str().unwrap(),
                mode,
            ))
            .unwrap();
            assert_eq!(&mine, recorded, "{mode:?}");
        }
        let plan = host_to_cli("claude-plan.jsonl")
            .into_iter()
            .find(|m| m["request"]["subtype"] == "set_permission_mode")
            .unwrap();
        let mine: Value =
            serde_json::from_str(&encode_set_permission_mode("mode1", PermissionMode::Plan))
                .unwrap();
        assert_eq!(mine, plan);
    }
    fn modes(of: Vec<Inbound>) -> Vec<PermissionMode> {
        of.into_iter()
            .filter_map(|i| match i {
                Inbound::Mode(mode) => Some(mode),
                _ => None,
            })
            .collect()
    }
    // S-PM-1
    #[test]
    fn the_mode_follows_the_answers_the_status_lines_and_the_init_of_each_turn() {
        // each change is reported three ways: the answer to the request, a status line a request later, the next init
        let mut seen = modes(replay("claude-mode.jsonl"));
        assert_eq!(seen.len(), 7, "{seen:?}");
        seen.dedup();
        assert_eq!(
            seen,
            [
                PermissionMode::AcceptEdits,
                PermissionMode::Ask,
                PermissionMode::Bypass
            ]
        );
        // approving the plan makes the CLI leave plan mode by itself: the app must hear it
        let plan = modes(replay("claude-plan.jsonl"));
        assert_eq!(plan.first(), Some(&PermissionMode::Plan));
        assert!(plan.contains(&PermissionMode::Ask), "{plan:?}");
    }
    // S-PM-1
    #[test]
    fn the_answer_to_set_permission_mode_is_the_mode_the_cli_took() {
        let ack = r#"{"type":"control_response","response":{"subtype":"success","request_id":"mode-1","response":{"mode":"bypassPermissions"}}}"#;
        assert_eq!(
            parse_line(ack, &mut Default::default()),
            vec![Inbound::Mode(PermissionMode::Bypass)]
        );
    }
    // S-PM-1
    #[test]
    fn a_refused_mode_is_a_notice_and_no_mode_but_other_error_replies_stay_silent() {
        // recorded: the CLI started without --allow-dangerously-skip-permissions, asked for bypass
        let refused = r#"{"type":"control_response","response":{"subtype":"error","request_id":"mode-3","error":"Cannot set permission mode to bypassPermissions because the session was not launched with --dangerously-skip-permissions","error_code":"bypass_not_launched"}}"#;
        assert_eq!(
            parse_line(refused, &mut Default::default()),
            vec![Inbound::Event(AgentEvent::Notice {
                text: "notice.permission_mode_refused".into()
            })]
        );
        let other = r#"{"type":"control_response","response":{"subtype":"error","request_id":"int-1","error":"x"}}"#;
        assert!(parse_line(other, &mut Default::default()).is_empty());
    }
    // S-PM-1
    #[test]
    fn a_mode_with_no_name_in_the_app_is_not_reported() {
        let mut st = Default::default();
        for line in [
            r#"{"type":"system","subtype":"status","status":null,"permissionMode":"dontAsk"}"#,
            r#"{"type":"system","subtype":"status","status":"requesting"}"#,
            r#"{"type":"system","subtype":"status","status":null,"permissionMode":null}"#,
        ] {
            assert!(modes(parse_line(line, &mut st)).is_empty(), "{line}");
        }
        assert_eq!(
            modes(parse_line(
                r#"{"type":"system","subtype":"status","status":null,"permissionMode":"default"}"#,
                &mut st
            )),
            [PermissionMode::Ask]
        );
    }

    /// The fixtures' reset times are 2026-11-20T07:30Z and 2026-11-24T18:30Z; this is a moment before both.
    const BEFORE_RESET: i64 = 1_795_150_000;

    fn limit_replay(name: &str, now: i64) -> (Vec<AgentEvent>, ClaudeParseState) {
        let mut st = ClaudeParseState {
            clock: Some(now),
            ..Default::default()
        };
        let events = cli_to_host(name)
            .iter()
            .flat_map(|line| parse_line(line, &mut st))
            .filter_map(|inbound| match inbound {
                Inbound::Event(event) => Some(event),
                _ => None,
            })
            .collect();
        (events, st)
    }

    fn refused(window: &str) -> String {
        json!({"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1_795_159_800_i64,
            "rateLimitType":window,"utilization":1.0}})
        .to_string()
    }

    const FAILED_RESULT: &str = r#"{"type":"result","subtype":"success","is_error":true,"api_error_status":429,"duration_ms":5,"result":"You've hit your limit"}"#;

    // S-SW-11
    #[test]
    fn claude_limit_rejected_maps_to_limit_reached() {
        let (events, mut st) = limit_replay(CLAUDE_LIMIT_REJECTED, BEFORE_RESET);
        let at = events
            .iter()
            .position(|e| matches!(e, AgentEvent::LimitReached { .. }))
            .expect("the refused turn ends as a limit");
        assert_eq!(
            events[at],
            AgentEvent::LimitReached {
                window: Some("five_hour".into()),
                model: None,
                resets_at: Some("2026-11-20T07:30:00Z".into()),
                // the CLI's own words: the `result` text
                message: Some("You've hit your 5-hour limit \u{b7} resets 2:30pm".into()),
            }
        );
        assert!(
            matches!(events.get(at + 1), Some(AgentEvent::TurnCompleted { .. })),
            "the turn ends right after the limit"
        );
        assert!(!events.iter().any(|e| matches!(e, AgentEvent::Error { .. })));
        // A second refused turn brings no new rate_limit_event: the kept refusal covers it (C2).
        let again = parse_line(FAILED_RESULT, &mut st);
        assert!(matches!(
            again.first(),
            Some(Inbound::Event(AgentEvent::LimitReached { .. }))
        ));
        // Once its reset time is past, the refusal no longer holds and the failure is an error again.
        st.clock = Some(1_795_159_800);
        let late = parse_line(FAILED_RESULT, &mut st);
        assert!(!late
            .iter()
            .any(|i| matches!(i, Inbound::Event(AgentEvent::LimitReached { .. }))));
        assert!(late
            .iter()
            .any(|i| matches!(i, Inbound::Event(AgentEvent::Error { .. }))));
    }

    // S-SW-11
    #[test]
    fn claude_limit_model_specific() {
        let (events, _) = limit_replay(CLAUDE_LIMIT_MODEL, BEFORE_RESET);
        assert!(events.contains(&AgentEvent::LimitReached {
            window: Some("seven_day_opus".into()),
            model: Some("opus".into()),
            resets_at: Some("2026-11-24T18:30:00Z".into()),
            message: Some("You've hit your Opus limit \u{b7} resets Nov 25, 1:30am".into()),
        }));
        // Only the CLI's own per-model types name a model; `seven_day_sonnet` is the weekly limit on some plans.
        for (window, model) in [
            ("seven_day_overage_included", Some("fable")),
            ("seven_day_sonnet", None),
            ("seven_day", None),
            ("five_hour", None),
            ("overage", None),
        ] {
            let mut st = ClaudeParseState {
                clock: Some(BEFORE_RESET),
                ..Default::default()
            };
            parse_line(&refused(window), &mut st);
            assert_eq!(
                parse_line(FAILED_RESULT, &mut st).first(),
                Some(&Inbound::Event(AgentEvent::LimitReached {
                    window: Some(window.into()),
                    model: model.map(Into::into),
                    resets_at: Some("2026-11-20T07:30:00Z".into()),
                    message: Some("You've hit your limit".into()),
                })),
                "{window}"
            );
        }
    }

    // S-SW-11
    #[test]
    fn claude_allowed_warning_is_not_a_limit() {
        for name in [
            "claude-deny.jsonl",
            "claude-image.jsonl",
            "claude-commands.jsonl",
        ] {
            let (events, _) = limit_replay(name, BEFORE_RESET);
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::RateLimit { .. })),
                "{name}"
            );
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::LimitReached { .. })),
                "{name}"
            );
        }
        // A later allowed or allowed_warning event replaces a refusal (C4); a refused window inside
        // `unifiedWindows` does not refuse while the top-level status allows.
        for later in [
            json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","resetsAt":1_795_159_800_i64,
                "rateLimitType":"five_hour","utilization":0.95}}),
            json!({"type":"rate_limit_event","rate_limit_info":{"status":"allowed","rateLimitType":"five_hour",
                "utilization":0.2,"unifiedWindows":{"seven_day":{"status":"rejected"}}}}),
        ] {
            let mut st = ClaudeParseState {
                clock: Some(BEFORE_RESET),
                ..Default::default()
            };
            parse_line(&refused("five_hour"), &mut st);
            assert!(
                matches!(
                    parse_line(FAILED_RESULT, &mut st).first(),
                    Some(Inbound::Event(AgentEvent::LimitReached { .. }))
                ),
                "until a later event, the refusal holds"
            );
            let out = parse_line(&later.to_string(), &mut st);
            assert!(matches!(
                out.as_slice(),
                [Inbound::Event(AgentEvent::RateLimit { .. })]
            ));
            let end = parse_line(FAILED_RESULT, &mut st);
            assert!(!end
                .iter()
                .any(|i| matches!(i, Inbound::Event(AgentEvent::LimitReached { .. }))));
            assert!(end
                .iter()
                .any(|i| matches!(i, Inbound::Event(AgentEvent::Error { .. }))));
        }
    }

    // S-CH-20: a failed turn says so right before its `TurnCompleted`, so the queue is held before the turn's end would
    // send it. A limited, an interrupted or a good turn does not.
    #[test]
    fn claude_failed_turn_says_so_before_it_ends() {
        let failed = parse_line(FAILED_RESULT, &mut ClaudeParseState::default());
        let at = failed
            .iter()
            .position(|i| *i == Inbound::TurnFailed)
            .expect("a failed turn says so");
        assert!(
            matches!(
                failed.get(at + 1),
                Some(Inbound::Event(AgentEvent::TurnCompleted { .. }))
            ),
            "{failed:?}"
        );
        let mut limited = ClaudeParseState {
            clock: Some(BEFORE_RESET),
            ..Default::default()
        };
        parse_line(&refused("five_hour"), &mut limited);
        let interrupted = cli_to_host("claude-interrupt.jsonl")
            .into_iter()
            .find(|line| line.contains(r#""type":"result""#))
            .expect("the recording ends its turn");
        for (name, out) in [
            ("limited", parse_line(FAILED_RESULT, &mut limited)),
            (
                "interrupted",
                parse_line(&interrupted, &mut ClaudeParseState::default()),
            ),
            (
                "success",
                parse_line(
                    r#"{"type":"result","subtype":"success","is_error":false,"duration_ms":5,"result":"done"}"#,
                    &mut ClaudeParseState::default(),
                ),
            ),
        ] {
            assert!(
                out.iter()
                    .any(|i| matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. }))),
                "{name}"
            );
            assert!(!out.contains(&Inbound::TurnFailed), "{name}: {out:?}");
        }
    }

    /// The `RateLimit` events one line gives, as (window, used_percent, resets_at).
    fn usage_of(line: &str) -> Vec<(String, f64, Option<String>)> {
        parse_line(line, &mut ClaudeParseState::default())
            .into_iter()
            .filter_map(|inbound| match inbound {
                Inbound::Event(AgentEvent::RateLimit {
                    window,
                    used_percent,
                    resets_at,
                }) => Some((window, used_percent, resets_at)),
                _ => None,
            })
            .collect()
    }

    /// The recorded `rate_limit_event` of `name` whose top-level `rateLimitType` is `window`.
    fn usage_row(name: &str, window: &str) -> String {
        cli_to_host(name)
            .into_iter()
            .find(|line| {
                let v: Value = serde_json::from_str(line).unwrap();
                v["type"] == "rate_limit_event" && v["rate_limit_info"]["rateLimitType"] == window
            })
            .unwrap_or_else(|| panic!("{name} has a {window} rate_limit_event"))
    }

    // S-ST-1
    #[test]
    fn claude_usage_reads_every_window() {
        let line = include_str!("../../../../fixtures/protocol/claude-subagent.jsonl")
            .lines()
            .nth(1)
            .unwrap();
        let usage = usage_of(line);
        let windows: Vec<&str> = usage.iter().map(|(w, ..)| w.as_str()).collect();
        assert_eq!(windows, ["five_hour", "seven_day"]);
        for ((window, used, resets_at), (want, at)) in usage
            .iter()
            .zip([(14.0, 1_795_002_000), (69.0, 1_795_053_600)])
        {
            assert!((used - want).abs() < 1e-9, "{window} {used}");
            assert_eq!(resets_at.as_deref(), Some(ts_to_rfc3339(at).as_str()));
        }
    }

    #[test]
    fn claude_usage_keeps_a_top_level_window_the_list_does_not_name() {
        let usage = usage_of(&usage_row(CLAUDE_LIMIT_MODEL, "seven_day_opus"));
        let mut windows: Vec<&str> = usage.iter().map(|(w, ..)| w.as_str()).collect();
        windows.sort_unstable();
        assert_eq!(windows, ["five_hour", "seven_day", "seven_day_opus"]);
        let (_, opus, resets_at) = usage.iter().find(|(w, ..)| w == "seven_day_opus").unwrap();
        assert!((opus - 100.0).abs() < 1e-9, "{opus}");
        assert_eq!(resets_at.as_deref(), Some("2026-11-24T18:30:00Z"));
    }

    #[test]
    fn claude_usage_does_not_count_a_window_twice() {
        let usage = usage_of(&usage_row("claude-deny.jsonl", "seven_day"));
        assert_eq!(usage.len(), 1, "{usage:?}");
        let (window, used, _) = &usage[0];
        assert_eq!(window, "seven_day");
        assert!((used - 84.0).abs() < 1e-9, "{used}");
    }

    fn codex_replay(name: &str) -> Vec<Inbound> {
        let mut st = codex::CodexParseState::default();
        cli_to_host(name)
            .iter()
            .flat_map(|line| codex::parse_line(line, &mut st))
            .collect()
    }

    fn failed_turn(info: Value) -> String {
        json!({"method":"turn/completed","params":{"turn":{"id":"t","status":"failed",
            "error":{"message":"You've hit your usage limit.","codexErrorInfo":info},"durationMs":5}}})
        .to_string()
    }

    // S-SW-11
    #[test]
    fn limit_turn_is_not_error() {
        use crate::model::SessionState;
        use crate::sessions::state::{next_state, StateInput};
        let claude = |name: &str| {
            let mut st = ClaudeParseState {
                clock: Some(BEFORE_RESET),
                ..Default::default()
            };
            cli_to_host(name)
                .iter()
                .flat_map(|line| parse_line(line, &mut st))
                .collect::<Vec<_>>()
        };
        for (name, inbound) in [
            (CLAUDE_LIMIT_REJECTED, claude(CLAUDE_LIMIT_REJECTED)),
            (CLAUDE_LIMIT_MODEL, claude(CLAUDE_LIMIT_MODEL)),
            (CODEX_LIMIT_REACHED, codex_replay(CODEX_LIMIT_REACHED)),
            (CODEX_LIMIT_MODEL, codex_replay(CODEX_LIMIT_MODEL)),
        ] {
            let end = inbound
                .iter()
                .filter_map(|i| match i {
                    Inbound::Event(event) => Some(event),
                    _ => None,
                })
                .fold(SessionState::Working, |state, event| {
                    next_state(state, &StateInput::Agent(event))
                });
            assert_eq!(end, SessionState::WaitingInput, "{name}");
        }
    }

    // S-SW-11
    #[test]
    fn unknown_error_stays_error() {
        let is_error = |out: &[Inbound]| {
            out.iter()
                .any(|i| matches!(i, Inbound::Event(AgentEvent::Error { .. })))
                && !out
                    .iter()
                    .any(|i| matches!(i, Inbound::Event(AgentEvent::LimitReached { .. })))
        };
        // Codex: only `usageLimitExceeded` is a limit; text that mentions a limit is not.
        for line in [
            failed_turn(json!("rateLimitExceeded")),
            failed_turn(json!("sessionBudgetExceeded")),
            failed_turn(json!("other")),
            failed_turn(json!({"responseTooManyFailedAttempts":{"httpStatusCode":429}})),
            failed_turn(Value::Null),
            json!({"method":"error","params":{"willRetry":false,
                "error":{"message":"You've hit your usage limit.","codexErrorInfo":null}}})
            .to_string(),
        ] {
            assert!(
                is_error(&codex::parse_line(
                    &line,
                    &mut codex::CodexParseState::default()
                )),
                "{line}"
            );
        }
        // The error notification of a limit says nothing: the turn's end carries the limit (X3).
        assert!(codex::parse_line(
            &json!({"method":"error","params":{"willRetry":false,
                "error":{"message":"You've hit your usage limit.","codexErrorInfo":"usageLimitExceeded"}}})
            .to_string(),
            &mut codex::CodexParseState::default()
        )
        .is_empty());
        // Claude: a 429 or a limit text without a refusal that holds stays an error (C3).
        let mut st = ClaudeParseState::default();
        for line in [
            r#"{"type":"result","subtype":"success","is_error":true,"api_error_status":429,"duration_ms":5,"result":"You've hit your 5-hour limit"}"#,
            r#"{"type":"result","subtype":"success","is_error":true,"duration_ms":5,"result":"usage limit reached"}"#,
        ] {
            assert!(is_error(&parse_line(line, &mut st)), "{line}");
        }
    }
}
