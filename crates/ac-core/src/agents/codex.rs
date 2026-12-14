use super::{
    event::{AgentEvent, AskOption, AskQuestion, PermissionDecision, TaskStatus, TaskUsage},
    preview,
    process::{LineProcess, ProcessKiller},
    ts_to_rfc3339, AgentHandle, Attachment, Inbound, InboundFn, ModeChange, SpawnOptions, UNSENT,
};
use crate::model::{AgentModel, PermissionMode};
use crate::{CoreError, Result};
use serde_json::{json, Value};
use std::{
    collections::{hash_map::Entry, HashMap},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct CodexParseState {
    pub thread_id: Option<String>,
    pub active_turn: Option<String>,
    pub pending_rate_read: Option<u64>,
    /// S-CH-19: the id of the thread request (2) and the thread it resumes, if any, until its reply comes.
    pending_thread: Option<(u64, Option<String>)>,
    items: HashMap<String, Value>,
    subagents: HashMap<String, CodexSubagent>,
    turn_in: u64,
    turn_out: u64,
    pub reject_now: Vec<String>,
    /// Requests to answer with a refusal that is a result (an MCP elicitation), not an error.
    pub decline_now: Vec<String>,
    /// The ids of the questions of each `item/tool/requestUserInput` not answered yet: the answer is keyed by them.
    questions: HashMap<String, Vec<String>>,
    permissions: HashMap<String, Value>,
    /// S-SW-11: the last snapshot that reached a limit (PROTOCOLS "Usage limits" X1): its `limitId` and the
    /// `LimitReached` that a turn the limit stops ends with.
    limit: Option<(Option<String>, AgentEvent)>,
    /// S-MD-1: the id of each model's Fast service tier (`priority`), and the model the CLI runs by default.
    fast_tiers: HashMap<String, String>,
    default_model: Option<String>,
}

struct CodexSubagent {
    description: String,
    /// The newest step of the current child turn: the progress line under the task title.
    last_step: String,
    task_id: Option<String>,
    token_offset: u64,
    total_tokens: Option<u64>,
    pending_end: Option<SubagentEnd>,
}

impl CodexSubagent {
    fn started(&self, id: &str) -> AgentEvent {
        AgentEvent::TaskStarted {
            id: id.into(),
            description: self.description.clone(),
            agent_type: Some("Codex".into()),
            background: false,
        }
    }

    fn usage(&self, duration_ms: Option<u64>) -> Option<TaskUsage> {
        (self.total_tokens.is_some() || duration_ms.is_some()).then_some(TaskUsage {
            total_tokens: self
                .total_tokens
                .map(|total| total.saturating_sub(self.token_offset)),
            tool_uses: None,
            duration_ms,
        })
    }

    fn finish(&mut self, end: SubagentEnd, duration_ms: Option<u64>) -> Option<AgentEvent> {
        let id = self.task_id.take()?;
        self.pending_end = None;
        Some(AgentEvent::TaskFinished {
            id,
            status: end.status,
            summary: end.summary,
            usage: self.usage(duration_ms),
        })
    }
}

struct SubagentEnd {
    status: TaskStatus,
    summary: Option<String>,
}

impl SubagentEnd {
    fn from_wire(status: &Value, summary: &Value) -> Option<Self> {
        let status = match status.as_str()? {
            "completed" => TaskStatus::Completed,
            "failed" | "errored" => TaskStatus::Failed,
            "interrupted" | "shutdown" => TaskStatus::Stopped,
            _ => return None,
        };
        Some(Self {
            status,
            summary: summary.as_str().map(str::to_owned),
        })
    }
}

pub fn parse_line(line: &str, st: &mut CodexParseState) -> Vec<Inbound> {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return vec![];
    };
    let method = v["method"].as_str();
    let mut out = Vec::new();
    if let Some(id) = v.get("id") {
        if let Some(method) = method {
            let request_id = id
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| id.to_string());
            let params = &v["params"];
            let tool = match method {
                "item/fileChange/requestApproval" => "Edit",
                "item/commandExecution/requestApproval" => "Bash",
                "item/tool/requestUserInput" => {
                    let asked = user_input_questions(params);
                    if asked.is_empty() {
                        // nothing to show means nothing to answer: refuse it rather than wait for ever
                        st.reject_now.push(request_id);
                        return vec![];
                    }
                    st.questions.insert(
                        request_id.clone(),
                        asked.iter().map(|(id, _)| id.clone()).collect(),
                    );
                    return vec![Inbound::QuestionAsk {
                        request_id,
                        questions: asked.into_iter().map(|(_, q)| q).collect(),
                    }];
                }
                // Codex also asks its own MCP tool approvals this way, but the answer of a form is not something the app can
                // collect yet: decline at once (not an error: the tool call fails cleanly) and say so.
                "mcpServer/elicitation/request" => {
                    st.decline_now.push(request_id);
                    return vec![Inbound::Event(AgentEvent::Notice {
                        text: "notice.codex_elicitation_declined".into(),
                    })];
                }
                _ => {
                    st.reject_now.push(request_id);
                    return if method == "item/permissions/requestApproval" {
                        vec![Inbound::Event(AgentEvent::Notice {
                            text: "notice.codex_permissions_unsupported".into(),
                        })]
                    } else {
                        vec![]
                    };
                }
            };
            let input = params["itemId"]
                .as_str()
                .and_then(|id| st.items.get(id))
                .map(|item| {
                    if tool == "Edit" {
                        json!({"changes":item["changes"]})
                    } else {
                        json!({"command":item["command"]})
                    }
                })
                .unwrap_or_else(|| params.clone());
            return vec![Inbound::PermissionAsk {
                choices: permission_choices(params),
                request_id: {
                    st.permissions.insert(request_id.clone(), params.clone());
                    request_id
                },
                tool: tool.into(),
                input,
            }];
        }
        if let Some(list) = v["result"]["data"]
            .as_array()
            .filter(|list| list.iter().all(|m| m["model"].is_string()))
        {
            let mut models: Vec<AgentModel> = list
                .iter()
                .filter_map(|m| {
                    let value: String = m["model"].as_str()?.into();
                    let mut supported_efforts: Vec<String> = m["supportedReasoningEfforts"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|e| e["reasoningEffort"].as_str())
                                .map(Into::into)
                                .collect()
                        })
                        .unwrap_or_default();
                    super::sort_efforts(&mut supported_efforts);
                    let fast_tier = fast_tier(m);
                    let is_default = m["isDefault"].as_bool().unwrap_or(false);
                    if let Some(tier) = &fast_tier {
                        st.fast_tiers.insert(value.clone(), tier.clone());
                    }
                    if is_default {
                        st.default_model = Some(value.clone());
                    }
                    Some(AgentModel {
                        display_name: m["displayName"].as_str()?.into(),
                        supported_efforts,
                        default_effort: m["defaultReasoningEffort"].as_str().map(Into::into),
                        is_default,
                        supports_fast: fast_tier.is_some(),
                        value,
                        ..Default::default()
                    })
                })
                .collect();
            mark_older(&mut models);
            return vec![Inbound::Models(models)];
        }
        let rate_read = st.pending_rate_read.is_some() && id.as_u64() == st.pending_rate_read;
        // S-CH-19: the reply to the thread request, and the thread it resumed if any
        let resumed = match st.pending_thread.take() {
            Some((thread_request, resumed)) if id.as_u64() == Some(thread_request) => resumed,
            pending => {
                st.pending_thread = pending;
                None
            }
        };
        let missing = resumed.filter(|thread| {
            v["error"]["message"].as_str().is_some_and(|message| {
                message.ends_with(&format!("no rollout found for thread id {thread}"))
            })
        });
        if let Some(agent_ref) = missing {
            out.push(AgentEvent::ConversationMissing { agent_ref });
        } else if rate_read && v.get("error").is_some() {
            // An API-key account is refused the rate-limit read at every start: that is not the session's error. It is
            // known by its request id, not its text, which no recording has (PROTOCOLS "Usage limits").
            st.pending_rate_read = None;
            tracing::debug!(error = %v["error"], "rate limits not available");
        } else if let Some(message) = v["error"]["message"].as_str() {
            out.push(AgentEvent::Error {
                message: message.into(),
            });
        } else if let Some(id) = v["result"]["thread"]["id"].as_str() {
            st.thread_id = Some(id.into());
            out.push(AgentEvent::SessionStarted {
                agent_ref: id.into(),
                model: v["result"]["model"].as_str().map(str::to_owned),
                run_id: None,
            });
        } else if let Some(id) = v["result"]["turn"]["id"].as_str() {
            st.active_turn = Some(id.into());
        } else if rate_read && v["result"].get("rateLimits").is_some() {
            st.pending_rate_read = None;
            out.extend(snapshot(&v["result"]["rateLimits"], st));
        }
        return out.into_iter().map(Inbound::Event).collect();
    }
    let p = &v["params"];
    let item = &p["item"];
    let method = method.unwrap_or("");
    // S-CH-20: the turn this `turn/completed` ends failed (not on a limit).
    let mut failed = false;
    if let Some(thread_id) = p["threadId"].as_str().filter(|thread_id| {
        st.thread_id
            .as_deref()
            .is_some_and(|root| root != *thread_id)
    }) {
        return subagent_notification(st, thread_id, method, p)
            .into_iter()
            .map(Inbound::Event)
            .collect();
    }
    match method {
        "turn/started" => {
            st.active_turn = p["turn"]["id"].as_str().map(str::to_owned);
            st.turn_in = 0;
            st.turn_out = 0;
            st.items.clear();
        }
        "item/started" => {
            if let Some(id) = item["id"].as_str() {
                if item["type"] == "commandExecution" {
                    out.push(AgentEvent::ToolStarted {
                        id: id.into(),
                        name: "Bash".into(),
                        input: json!({"command":item["command"]}),
                    });
                    st.items.insert(id.into(), item.clone());
                } else if item["type"] == "fileChange" {
                    st.items.insert(id.into(), item.clone());
                }
            }
        }
        "item/completed" => {
            if let Some(id) = item["id"].as_str() {
                match item["type"].as_str().unwrap_or("") {
                    "agentMessage" => {
                        if let Some(text) = item["text"].as_str().filter(|text| !text.is_empty()) {
                            out.push(AgentEvent::AssistantText {
                                id: id.into(),
                                text: text.into(),
                            });
                        }
                    }
                    "reasoning" => out.push(AgentEvent::Thinking {
                        id: id.into(),
                        summary: item["summary"]
                            .as_array()
                            .and_then(|a| a.iter().find_map(|s| s["text"].as_str()))
                            .map(str::to_owned),
                    }),
                    "contextCompaction" => out.push(AgentEvent::Notice {
                        text: "notice.codex_context_compacted".into(),
                    }),
                    "commandExecution" => out.push(AgentEvent::ToolFinished {
                        id: id.into(),
                        ok: item["exitCode"].as_i64() == Some(0),
                        output_preview: preview(&item["aggregatedOutput"]),
                    }),
                    "fileChange" => out.extend(file_changes(id, item)),
                    "collabAgentToolCall" => collab_subagent(st, item, &mut out),
                    "subAgentActivity" => subagent_activity(st, item, &mut out),
                    _ => {}
                }
                st.items.remove(id);
            }
        }
        "item/agentMessage/delta" => {
            if let (Some(id), Some(delta)) = (p["itemId"].as_str(), p["delta"].as_str()) {
                out.push(AgentEvent::AssistantDelta {
                    id: id.into(),
                    delta: delta.into(),
                });
            }
        }
        "thread/tokenUsage/updated" => {
            if let (Some(used_tokens), Some(max_tokens)) = (
                p["tokenUsage"]["last"]["totalTokens"].as_u64(),
                p["tokenUsage"]["modelContextWindow"].as_u64(),
            ) {
                if max_tokens > 0 {
                    out.push(AgentEvent::ContextUsage {
                        used_tokens,
                        max_tokens,
                        percent: used_tokens as f64 / max_tokens as f64 * 100.0,
                    });
                }
            }
            st.turn_in = st
                .turn_in
                .saturating_add(p["tokenUsage"]["last"]["inputTokens"].as_u64().unwrap_or(0));
            st.turn_out = st.turn_out.saturating_add(
                p["tokenUsage"]["last"]["outputTokens"]
                    .as_u64()
                    .unwrap_or(0),
            );
        }
        "account/rateLimits/updated" => {
            out.extend(snapshot(&p["rateLimits"], st));
        }
        "turn/completed" => {
            let turn = &p["turn"];
            // A parent activity can arrive ahead of the child's own terminal frame. Prefer the latter for status
            // and duration, then use any remaining collaboration status when the parent turn closes.
            for child in st.subagents.values_mut() {
                if let Some(end) = child.pending_end.take() {
                    out.extend(child.finish(end, None));
                }
            }
            // S-SW-11 (X2): a turn the usage limit stopped ends as that limit, not as an error; without a kept
            // snapshot the limit has no window, reset or model. The CLI's own words about it are the turn's error.
            let limited = turn["status"] == "failed"
                && turn["error"]["codexErrorInfo"] == "usageLimitExceeded";
            if limited {
                let mut limit = st.limit.as_ref().map_or(
                    AgentEvent::LimitReached {
                        window: None,
                        model: None,
                        resets_at: None,
                        message: None,
                    },
                    |(_, event)| event.clone(),
                );
                if let AgentEvent::LimitReached { message, .. } = &mut limit {
                    *message = turn["error"]["message"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(Into::into);
                }
                out.push(limit);
            }
            out.push(AgentEvent::TurnCompleted {
                duration_ms: turn["durationMs"].as_u64(),
                input_tokens: Some(st.turn_in),
                output_tokens: Some(st.turn_out),
                cost_usd: None,
            });
            failed = turn["status"] == "failed" && !limited;
            if failed {
                out.push(AgentEvent::Error {
                    message: turn["error"]["message"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        // C5: a key the UI translates; the CLI's own text above stays raw
                        .unwrap_or("notice.agent_error")
                        .into(),
                });
            }
            st.active_turn = None;
            st.items.clear();
        }
        // A retryable error is transient; the turn continues, so it must not flip the session to Error.
        "error" if p["willRetry"] == true => {}
        // S-SW-11 (X3): the `turn/completed` after it carries the limit.
        "error" if p["error"]["codexErrorInfo"] == "usageLimitExceeded" => {}
        "error" => {
            if let Some(message) = p["error"]["message"]
                .as_str()
                .or_else(|| p["message"].as_str())
            {
                out.push(AgentEvent::Error {
                    message: message.into(),
                });
            }
        }
        _ => {}
    }
    let mut inbound: Vec<Inbound> = out.into_iter().map(Inbound::Event).collect();
    if failed {
        super::turn_failed(&mut inbound);
    }
    inbound
}

fn file_changes<'a>(id: &'a str, item: &'a Value) -> impl Iterator<Item = AgentEvent> + 'a {
    item["changes"]
        .as_array()
        .filter(|_| item["status"] == "completed")
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(move |(i, change)| {
            Some(AgentEvent::FileChanged {
                id: format!("{id}:{i}"),
                path: change["path"].as_str()?.into(),
                kind: change["kind"]["type"].as_str()?.into(),
                diff: change["diff"].as_str().map(str::to_owned),
            })
        })
}

fn start_subagent(
    st: &mut CodexParseState,
    thread_id: &str,
    item: &Value,
    description: &str,
    detail: &str,
    out: &mut Vec<AgentEvent>,
) {
    let Entry::Vacant(slot) = st.subagents.entry(thread_id.into()) else {
        return;
    };
    let child = slot.insert(CodexSubagent {
        description: description.into(),
        last_step: String::new(),
        task_id: Some(thread_id.into()),
        token_offset: 0,
        total_tokens: None,
        pending_end: None,
    });
    out.push(child.started(thread_id));
    out.extend(subagent_step(thread_id, item, None, detail, None));
}

fn subagent_step(
    task_id: &str,
    item: &Value,
    tool: Option<&str>,
    text: &str,
    ok: Option<bool>,
) -> Option<AgentEvent> {
    Some(AgentEvent::TaskStep {
        task_id: task_id.into(),
        id: item["id"].as_str()?.into(),
        tool: tool.map(str::to_owned),
        text: text.into(),
        ok,
        model: item["model"].as_str().map(str::to_owned),
    })
}

fn remember_subagent_end(st: &mut CodexParseState, thread_id: &str, end: Option<SubagentEnd>) {
    if let Some((child, end)) = st.subagents.get_mut(thread_id).zip(end) {
        if child.task_id.is_some() {
            child.pending_end = Some(end);
        }
    }
}

fn collab_subagent(st: &mut CodexParseState, item: &Value, out: &mut Vec<AgentEvent>) {
    if item["tool"] == "spawnAgent" && item["status"] == "completed" {
        if let Some(receivers) = item["receiverThreadIds"].as_array() {
            let description = item["prompt"].as_str().unwrap_or_default();
            for thread_id in receivers.iter().filter_map(Value::as_str) {
                start_subagent(st, thread_id, item, description, description, out);
            }
        }
    }
    if let Some(states) = item["agentsStates"].as_object() {
        for (thread_id, state) in states {
            remember_subagent_end(
                st,
                thread_id,
                SubagentEnd::from_wire(&state["status"], &state["message"]),
            );
        }
    }
}

fn subagent_activity(st: &mut CodexParseState, item: &Value, out: &mut Vec<AgentEvent>) {
    let Some(thread_id) = item["agentThreadId"].as_str() else {
        return;
    };
    let path = item["agentPath"].as_str().unwrap_or_default();
    match item["kind"].as_str() {
        Some("started") => {
            let description = path.rsplit('/').next().unwrap_or_default();
            start_subagent(st, thread_id, item, description, path, out);
        }
        Some("interacted") => {
            if let Some(task_id) = st
                .subagents
                .get(thread_id)
                .and_then(|child| child.task_id.as_deref())
            {
                out.extend(subagent_step(task_id, item, None, path, None));
            }
        }
        Some("completed" | "interrupted") => {
            remember_subagent_end(
                st,
                thread_id,
                SubagentEnd::from_wire(&item["kind"], &Value::Null),
            );
        }
        _ => {}
    }
}

fn subagent_notification(
    st: &mut CodexParseState,
    thread_id: &str,
    method: &str,
    params: &Value,
) -> Vec<AgentEvent> {
    let Some(child) = st.subagents.get_mut(thread_id) else {
        return vec![];
    };
    if method == "turn/started" && child.task_id.is_none() {
        let Some(turn_id) = params["turn"]["id"].as_str() else {
            return vec![];
        };
        let task_id = format!("{thread_id}:{turn_id}");
        let started = child.started(&task_id);
        child.task_id = Some(task_id);
        child.last_step.clear();
        child.token_offset = child.total_tokens.take().unwrap_or(child.token_offset);
        return vec![started];
    }
    let Some(task_id) = child.task_id.as_deref() else {
        return vec![];
    };
    let item = &params["item"];
    let mut out = Vec::new();
    match method {
        "thread/tokenUsage/updated" => {
            if let Some(tokens) = params["tokenUsage"]["total"]["totalTokens"].as_u64() {
                child.total_tokens = Some(tokens);
                out.push(AgentEvent::TaskProgress {
                    id: task_id.into(),
                    description: child.last_step.clone(),
                    usage: child.usage(None),
                    last_tool: None,
                });
            }
        }
        "turn/completed" => {
            let turn = &params["turn"];
            if let Some(end) = SubagentEnd::from_wire(&turn["status"], &turn["error"]["message"]) {
                out.extend(child.finish(end, turn["durationMs"].as_u64()));
            }
        }
        "item/started" | "item/completed" => {
            let Some(id) = item["id"].as_str() else {
                return out;
            };
            let completed = method == "item/completed";
            match item["type"].as_str() {
                Some("agentMessage") if completed => {
                    if let Some(text) = item["text"].as_str().filter(|text| !text.is_empty()) {
                        child.last_step = text.into();
                        out.extend(subagent_step(task_id, item, None, text, None));
                    }
                }
                Some("commandExecution" | "fileChange") => {
                    let (tool, text, ok) = if item["type"] == "commandExecution" {
                        (
                            "Bash",
                            &item["command"],
                            Some(item["exitCode"].as_i64() == Some(0)),
                        )
                    } else {
                        (
                            "Edit",
                            &item["changes"][0]["path"],
                            item["status"].as_str().map(|status| status == "completed"),
                        )
                    };
                    let text = text.as_str().unwrap_or_default();
                    child.last_step = text.into();
                    out.extend(subagent_step(
                        task_id,
                        item,
                        Some(tool),
                        text,
                        if completed { ok } else { None },
                    ));
                    // No FileChanged: the step names the file, and the parent's turn did not make this edit (like
                    // Claude's sub-agents).
                    if completed {
                        st.items.remove(id);
                    } else {
                        // Approval requests still use the normal item lookup.
                        st.items.insert(id.into(), item.clone());
                    }
                }
                Some("collabAgentToolCall") if completed => collab_subagent(st, item, &mut out),
                Some("subAgentActivity") if completed => subagent_activity(st, item, &mut out),
                _ => {}
            }
        }
        _ => {}
    }
    out
}

/// The questions of an `item/tool/requestUserInput` with their ids (the answers are keyed by id) (S-CH-11).
fn user_input_questions(params: &Value) -> Vec<(String, AskQuestion)> {
    params["questions"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|q| {
                    Some((
                        q["id"].as_str()?.to_owned(),
                        AskQuestion {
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
                            multi_select: false,
                            allow_other: q["isOther"].as_bool().unwrap_or(false),
                            secret: q["isSecret"].as_bool().unwrap_or(false),
                        },
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A rate-limit snapshot (`account/rateLimits/updated` or the read reply): keeps a reached limit (S-SW-11, X1) and
/// gives the account's windows. A per-model bucket (`limitId` other than `codex`) is no window of the account, so it
/// gives no `RateLimit` (PROTOCOLS "Usage limits", decided in M15-T03).
fn snapshot(limits: &Value, st: &mut CodexParseState) -> Vec<AgentEvent> {
    let id = limits["limitId"].as_str();
    match limits.get("rateLimitReachedType") {
        Some(Value::String(kind)) => {
            // `rate_limit_reached`: the window at 100 %, the later reset when both are; credits and spend caps
            // (`workspace_*`) have no window or reset time.
            let window = (kind == "rate_limit_reached")
                .then(|| {
                    ["primary", "secondary"]
                        .into_iter()
                        .map(|name| &limits[name])
                        .filter(|w| w["usedPercent"].as_f64().is_some_and(|used| used >= 100.0))
                        .max_by_key(|w| w["resetsAt"].as_i64())
                })
                .flatten();
            st.limit = Some((
                id.map(Into::into),
                AgentEvent::LimitReached {
                    window: window
                        .and_then(|w| w["windowDurationMins"].as_u64())
                        .map(window_name),
                    model: id
                        .filter(|id| *id != "codex")
                        .and(limits["normalModelSlug"].as_str())
                        .map(Into::into),
                    resets_at: window
                        .and_then(|w| w["resetsAt"].as_i64())
                        .map(ts_to_rfc3339),
                    message: None,
                },
            ));
        }
        // Not reached any more: clears a limit kept from the same bucket only.
        Some(_)
            if st
                .limit
                .as_ref()
                .is_some_and(|(kept, _)| kept.as_deref() == id) =>
        {
            st.limit = None
        }
        // A sparse update without the field (or another bucket) leaves the kept limit as it is.
        _ => {}
    }
    if id.is_some_and(|id| id != "codex") {
        return vec![];
    }
    rate_limit_events(limits)
}

fn rate_limit_events(limits: &Value) -> Vec<AgentEvent> {
    ["primary", "secondary"]
        .into_iter()
        .filter_map(|name| {
            let window = &limits[name];
            Some(AgentEvent::RateLimit {
                window: window_name(window["windowDurationMins"].as_u64()?),
                used_percent: window["usedPercent"].as_f64()?,
                resets_at: window["resetsAt"].as_i64().map(ts_to_rfc3339),
            })
        })
        .collect()
}

pub fn window_name(mins: u64) -> String {
    match mins {
        300 => "five_hour".into(),
        10080 => "seven_day".into(),
        _ => format!("{mins}m"),
    }
}

/// S-MD-1: the model's Fast service tier: the one named Fast (`priority` in `codex-model-list.jsonl`), or the bare
/// `fast` of older catalogs.
fn fast_tier(model: &Value) -> Option<String> {
    let named = model["serviceTiers"].as_array().and_then(|tiers| {
        tiers.iter().find_map(|tier| {
            let fast = |key: &str| {
                tier[key]
                    .as_str()
                    .is_some_and(|v| v.eq_ignore_ascii_case("fast"))
            };
            (fast("name") || fast("id")).then(|| tier["id"].as_str().map(str::to_owned))?
        })
    });
    named.or_else(|| {
        model["additionalSpeedTiers"]
            .as_array()?
            .iter()
            .any(|tier| tier == "fast")
            .then(|| "fast".to_owned())
    })
}

/// S-MD-1: `gpt-6.1-sol` beside `gpt-6.2-sol` is an older model: its family (`gpt-…-sol`) lists a newer version. The
/// default is never older.
fn mark_older(models: &mut [AgentModel]) {
    fn version(id: &str) -> Option<(String, Vec<u32>)> {
        let mut parts = id.splitn(3, '-');
        let prefix = parts.next()?;
        let version = parts
            .next()?
            .split('.')
            .map(|n| n.parse().ok())
            .collect::<Option<Vec<u32>>>()?;
        Some((format!("{prefix}-{}", parts.next().unwrap_or("")), version))
    }
    let versions: Vec<_> = models.iter().map(|m| version(&m.value)).collect();
    for (model, own) in models.iter_mut().zip(&versions) {
        model.older = !model.is_default
            && own.as_ref().is_some_and(|(family, own)| {
                versions
                    .iter()
                    .flatten()
                    .any(|(other, newer)| other == family && newer > own)
            });
    }
}

pub fn encode_request(id: u64, method: &str, params: Value) -> String {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}).to_string()
}

pub fn encode_notification(method: &str) -> String {
    json!({"jsonrpc":"2.0","method":method}).to_string()
}

fn rpc_id(id: &str) -> Value {
    id.parse::<i64>()
        .map(Value::from)
        .or_else(|_| id.parse::<u64>().map(Value::from))
        .unwrap_or_else(|_| Value::String(id.into()))
}

pub fn encode_response(id: &str, result: Value) -> String {
    json!({"jsonrpc":"2.0","id":rpc_id(id),"result":result}).to_string()
}

pub fn encode_error(id: &str, code: i64, message: &str) -> String {
    json!({"jsonrpc":"2.0","id":rpc_id(id),"error":{"code":code,"message":message}}).to_string()
}

/// Additional decisions come only from availableDecisions (S-PM-4), including the amendment verbatim.
fn permission_choices(params: &Value) -> Vec<PermissionDecision> {
    let mut choices = Vec::new();
    for value in params["availableDecisions"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let choice = if value == "acceptForSession" {
            Some(PermissionDecision::AllowForSession)
        } else if value.get("acceptWithExecpolicyAmendment").is_some() {
            Some(PermissionDecision::AllowWithExecpolicy)
        } else {
            None
        };
        if let Some(choice) = choice {
            if !choices.contains(&choice) {
                choices.push(choice);
            }
        }
    }
    choices
}

pub fn encode_permission(
    id: &str,
    decision: &PermissionDecision,
    params: &Value,
) -> Result<String> {
    let answer = match decision {
        PermissionDecision::Allow => json!("accept"),
        PermissionDecision::Deny { .. } => json!("decline"),
        extra => {
            if !permission_choices(params).contains(extra) {
                return Err(CoreError::Invalid(
                    "This permission decision was not offered".into(),
                ));
            }
            match extra {
                PermissionDecision::AllowForSession => json!("acceptForSession"),
                PermissionDecision::AllowWithExecpolicy => params["availableDecisions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|v| v.get("acceptWithExecpolicyAmendment").is_some())
                    .unwrap()
                    .clone(),
                _ => {
                    return Err(CoreError::Invalid(
                        "This permission decision was not offered".into(),
                    ))
                }
            }
        }
    };
    Ok(encode_response(id, json!({"decision":answer})))
}

/// The answer to an `item/tool/requestUserInput` (S-CH-11): the answers per question id; a refusal is an error reply,
/// which the turn takes as "cancelled" and goes on (an empty `answers` leaves it waiting).
pub fn encode_question_answer(
    request_id: &str,
    question_ids: &[String],
    answers: Option<&[Vec<String>]>,
) -> String {
    match answers {
        Some(answers) => {
            let given: serde_json::Map<String, Value> = question_ids
                .iter()
                .zip(answers)
                .map(|(id, a)| (id.clone(), json!({"answers":a})))
                .collect();
            encode_response(request_id, json!({"answers":given}))
        }
        None => encode_error(request_id, -32000, "The user declined to answer."),
    }
}

/// The refusal of an MCP elicitation, which the app cannot show yet (S-CH-11).
pub fn encode_elicitation_decline(request_id: &str) -> String {
    encode_response(
        request_id,
        json!({"action":"decline","content":null,"_meta":null}),
    )
}

/// What a mode comes to for Codex when a thread starts (S-PM-1): when it asks, and how far it can reach. `on-request` with a
/// workspace sandbox is Codex's own "Auto" preset; `never` with full access is its "Full Access". Codex has no plan mode here,
/// so that one asks as much as `Ask` does rather than ever something looser.
fn thread_policy(mode: PermissionMode) -> Value {
    let (approval, sandbox) = codex_policy(mode);
    json!({"approvalPolicy":approval,"sandbox":sandbox})
}

pub(crate) fn codex_policy(mode: PermissionMode) -> (&'static str, &'static str) {
    match mode {
        PermissionMode::Ask | PermissionMode::Plan => ("untrusted", "workspace-write"),
        PermissionMode::AcceptEdits => ("on-request", "workspace-write"),
        PermissionMode::Bypass => ("never", "danger-full-access"),
    }
}

/// The same for `turn/start`, whose override stays in force for the next turns too: so every turn says it.
fn turn_policy(mode: PermissionMode) -> Value {
    let (approval, sandbox) = match mode {
        PermissionMode::Ask | PermissionMode::Plan => ("untrusted", "workspaceWrite"),
        PermissionMode::AcceptEdits => ("on-request", "workspaceWrite"),
        PermissionMode::Bypass => ("never", "dangerFullAccess"),
    };
    json!({"approvalPolicy":approval,"sandboxPolicy":{"type":sandbox}})
}

pub fn user_input(text: &str, attachments: &[Attachment]) -> Value {
    let mut text = text.to_owned();
    for a in attachments {
        if let Attachment::File { path } = a {
            text.push_str(&format!("\n@{}", path.display()));
        }
    }
    let mut input = vec![json!({"type":"text","text":text,"text_elements":[]})];
    for a in attachments {
        if let Attachment::Image { path, .. } = a {
            input.push(json!({"type":"localImage","path":path}));
        }
    }
    json!(input)
}

pub struct CodexHandle {
    process: Arc<Mutex<Option<LineProcess>>>,
    state: Arc<Mutex<CodexParseState>>,
    next_id: AtomicU64,
    model: Option<String>,
    effort: Option<String>,
    /// S-MD-1: the Fast tier on each new turn when on, the standard one when off, none while `None`.
    fast: Option<bool>,
    /// What each new turn is started with (S-PM-1).
    mode: PermissionMode,
    /// Set by the exit callback: a wait for the thread ends then (S-RS-6).
    exited: Arc<AtomicBool>,
}

impl CodexHandle {
    #[cfg(test)]
    pub(crate) fn test_without_thread() -> Self {
        Self {
            process: Arc::new(Mutex::new(None)),
            state: Arc::new(Mutex::new(CodexParseState::default())),
            next_id: AtomicU64::new(1),
            model: None,
            effort: None,
            fast: None,
            mode: PermissionMode::Ask,
            exited: Arc::new(AtomicBool::new(false)),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_with_broken_input_pipe() -> Self {
        let (exited, exit_rx) = std::sync::mpsc::channel();
        let process = LineProcess::spawn(
            &std::env::current_exe().unwrap(),
            &[
                "--exact".into(),
                "agents::codex::tests::no_such_test".into(),
            ],
            &std::env::temp_dir(),
            &[],
            Box::new(|_| {}),
            Box::new(move |_| {
                let _ = exited.send(());
            }),
        )
        .unwrap();
        exit_rx.recv_timeout(Duration::from_secs(30)).unwrap();
        let handle = Self::test_without_thread();
        *handle.process.lock().unwrap() = Some(process);
        handle.state.lock().unwrap().thread_id = Some("thread".into());
        handle
    }
    pub fn spawn(opts: SpawnOptions, on_inbound: InboundFn) -> Result<CodexHandle> {
        Self::spawn_with_args(opts, on_inbound, Vec::new())
    }

    pub(crate) fn spawn_with_args(
        opts: SpawnOptions,
        on_inbound: InboundFn,
        extra_args: Vec<String>,
    ) -> Result<CodexHandle> {
        let state = Arc::new(Mutex::new(CodexParseState {
            pending_rate_read: Some(3),
            // `thread/start` or `thread/resume` is the second request, after `initialize`
            pending_thread: Some((2, opts.resume_ref.clone())),
            ..Default::default()
        }));
        // The reader also replies to server requests. Hold this lock through
        // spawn so even an unsolicited startup request has a writable process.
        let process = Arc::new(Mutex::new(None::<LineProcess>));
        let mut slot = process.lock().unwrap();
        let reader_process = Arc::downgrade(&process);
        let reader_state = state.clone();
        let reader_inbound = on_inbound.clone();
        let exited = Arc::new(AtomicBool::new(false));
        let exit_flag = exited.clone();
        let program = opts
            .program
            .as_deref()
            .unwrap_or_else(|| Path::new("codex"));
        let program = crate::proc::find_cli(program)?;
        let mut args = vec!["app-server".to_owned()];
        args.extend(extra_args);
        let env = opts.env;
        let child = LineProcess::spawn_with_tail(
            &program,
            &args,
            &opts.cwd,
            &env,
            &opts.env_remove,
            Box::new(move |line| {
                let (inbound, rejects, declines) = {
                    let mut state = reader_state.lock().unwrap();
                    let inbound = parse_line(&line, &mut state);
                    (
                        inbound,
                        std::mem::take(&mut state.reject_now),
                        std::mem::take(&mut state.decline_now),
                    )
                };
                for id in declines {
                    if let Some(process) = reader_process.upgrade() {
                        let result = process
                            .lock()
                            .unwrap()
                            .as_ref()
                            .expect("spawned process")
                            .write_line(&encode_elicitation_decline(&id));
                        if let Err(error) = result {
                            reader_inbound(Inbound::Event(AgentEvent::Error {
                                message: error.to_string(),
                            }));
                        }
                    }
                }
                let unsupported_profile = inbound.iter().any(|i| matches!(i,
                    Inbound::Event(AgentEvent::Notice { text }) if text == "notice.codex_permissions_unsupported"));
                for id in rejects {
                    if let Some(process) = reader_process.upgrade() {
                        let message = if unsupported_profile {
                            "agent-console does not support permission profiles"
                        } else {
                            "agent-console does not support this request"
                        };
                        let result = process
                            .lock()
                            .unwrap()
                            .as_ref()
                            .expect("spawned process")
                            .write_line(&encode_error(&id, -32601, message));
                        if let Err(error) = result {
                            reader_inbound(Inbound::Event(AgentEvent::Error {
                                message: error.to_string(),
                            }));
                        }
                    }
                }
                for item in inbound {
                    reader_inbound(item);
                }
            }),
            Box::new(move |code, stderr_tail| {
                exit_flag.store(true, Ordering::Release);
                on_inbound(Inbound::Event(AgentEvent::Exited {
                    code,
                    run_id: None,
                    // S-CH-8: a clean exit carries none
                    stderr_tail: stderr_tail.filter(|_| code != Some(0)),
                }))
            }),
        )?;
        *slot = Some(child);
        drop(slot);
        let handle = Self {
            process,
            state,
            next_id: AtomicU64::new(1),
            model: opts.model,
            effort: opts.effort,
            fast: opts.fast,
            mode: opts.permission_mode,
            exited,
        };
        handle.request("initialize", json!({
            "clientInfo":{"name":"agent-console","title":null,"version":env!("CARGO_PKG_VERSION")},
            "capabilities":{"experimentalApi":false}
        }))?;
        handle.write_line(&encode_notification("initialized"))?;
        let mut params = thread_policy(handle.mode);
        params["cwd"] = json!(opts.cwd);
        if let Some(model) = &handle.model {
            params["model"] = json!(model);
        }
        let method = if let Some(resume) = opts.resume_ref {
            params["threadId"] = json!(resume);
            "thread/resume"
        } else {
            "thread/start"
        };
        handle.request(method, params)?;
        handle.request("account/rateLimits/read", Value::Null)?;
        handle.request("model/list", json!({}))?;
        Ok(handle)
    }

    fn write_line(&self, line: &str) -> Result<()> {
        self.process
            .lock()
            .unwrap()
            .as_ref()
            .expect("spawned process")
            .write_line(line)
    }

    fn request(&self, method: &str, params: Value) -> Result<()> {
        self.write_line(&encode_request(
            self.next_id.fetch_add(1, Ordering::Relaxed),
            method,
            params,
        ))
    }

    fn thread_id(&self) -> Result<String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(id) = self.state.lock().unwrap().thread_id.clone() {
                return Ok(id);
            }
            // A Codex that ended starts no thread: nothing of the message went out (S-RS-6).
            if self.exited.load(Ordering::Acquire) {
                return Err(CoreError::Process(format!(
                    "{UNSENT}: Codex exited before it started a thread"
                )));
            }
            if Instant::now() >= deadline {
                return Err(CoreError::Invalid("Codex did not start a thread".into()));
            }
            // ponytail: polling; a Condvar if startup latency matters
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn turn(&self, text: &str, attachments: &[String], steer: bool) -> Result<()> {
        self.turn_gated(text, attachments, steer, &mut || Ok(()))
    }

    fn turn_gated(
        &self,
        text: &str,
        attachments: &[String],
        steer: bool,
        gate: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        let thread_id = self.thread_id()?;
        let active_turn = self
            .state
            .lock()
            .unwrap()
            .active_turn
            .clone()
            .filter(|_| steer);
        let attachments = attachments
            .iter()
            .map(|p| Attachment::from_path(p))
            .collect::<Result<Vec<_>>>()?;
        let mut params = json!({"threadId":thread_id,"input":user_input(text, &attachments)});
        let method = if let Some(turn) = active_turn {
            params["expectedTurnId"] = json!(turn);
            "turn/steer"
        } else {
            // Null clears a sticky override and follows the CLI's default on the next turn.
            params["model"] = json!(self.model);
            params["effort"] = json!(self.effort);
            // A tier stays in force for later turns, so off is said too ("default" is the standard speed).
            let tier = match self.fast {
                Some(true) => {
                    let st = self.state.lock().unwrap();
                    self.model
                        .as_ref()
                        .or(st.default_model.as_ref())
                        .and_then(|model| st.fast_tiers.get(model).cloned())
                }
                Some(false) => Some("default".into()),
                None => None,
            };
            if let Some(tier) = tier {
                params["serviceTier"] = json!(tier);
            }
            if let Value::Object(policy) = turn_policy(self.mode) {
                params
                    .as_object_mut()
                    .expect("params is an object")
                    .extend(policy);
            }
            "turn/start"
        };
        gate()?;
        self.request_acked(method, params)
    }

    /// Like `request`, but returns when the writer thread has written the line or could not: the `Ok` of a turn says the
    /// agent has it, and `agents::is_unsent` tells an `Err` that put nothing in the pipe from one that may be a cut line.
    fn request_acked(&self, method: &str, params: Value) -> Result<()> {
        let line = encode_request(self.next_id.fetch_add(1, Ordering::Relaxed), method, params);
        // The lock goes before the wait: the reader of the agent's output takes it to answer the agent.
        let pending = self
            .process
            .lock()
            .unwrap()
            .as_ref()
            .expect("spawned process")
            .submit(&line)?;
        pending.wait()
    }
}

impl AgentHandle for CodexHandle {
    fn send_gated(
        &mut self,
        text: &str,
        attachments: &[String],
        steer: bool,
        gate: &mut dyn FnMut() -> Result<()>,
    ) -> Result<()> {
        self.turn_gated(text, attachments, steer, gate)
    }
    fn send(&mut self, text: &str, attachments: &[String]) -> Result<()> {
        self.turn(text, attachments, false)
    }

    fn steer(&mut self, text: &str, attachments: &[String]) -> Result<()> {
        self.turn(text, attachments, true)
    }

    fn interrupt(&mut self) -> Result<()> {
        let state = self.state.lock().unwrap();
        let Some(turn) = &state.active_turn else {
            return Ok(());
        };
        let params = json!({"threadId":state.thread_id,"turnId":turn});
        drop(state);
        self.request("turn/interrupt", params)
    }

    fn answer_permission(&mut self, request_id: &str, decision: &PermissionDecision) -> Result<()> {
        let params = self
            .state
            .lock()
            .unwrap()
            .permissions
            .get(request_id)
            .cloned()
            .ok_or_else(|| CoreError::NotFound(request_id.into()))?;
        self.write_line(&encode_permission(request_id, decision, &params)?)?;
        self.state.lock().unwrap().permissions.remove(request_id);
        if let PermissionDecision::Deny {
            reason: Some(reason),
        } = decision
        {
            let reason = format!("Denied: {reason}");
            let root = self.state.lock().unwrap().thread_id.clone();
            let child = params["threadId"]
                .as_str()
                .filter(|thread_id| Some(*thread_id) != root.as_deref());
            if let Some(thread_id) = child {
                if let Some(turn_id) = params["turnId"].as_str() {
                    self.request_acked(
                        "turn/steer",
                        json!({
                            "threadId": thread_id,
                            "expectedTurnId": turn_id,
                            "input": user_input(&reason, &[]),
                        }),
                    )?;
                }
            } else {
                self.steer(&reason, &[])?;
            }
        }
        Ok(())
    }

    fn answer_question(&mut self, request_id: &str, answers: Option<&[Vec<String>]>) -> Result<()> {
        let ids = self
            .state
            .lock()
            .unwrap()
            .questions
            .remove(request_id)
            .ok_or_else(|| CoreError::NotFound(request_id.into()))?;
        self.write_line(&encode_question_answer(request_id, &ids, answers))
    }

    /// Nothing to ask: the policy goes with the next `turn/start`, so the change is the session's at once.
    fn set_permission_mode(&mut self, mode: PermissionMode) -> Result<ModeChange> {
        self.mode = mode;
        Ok(ModeChange::Applied)
    }

    fn set_model_settings(
        &mut self,
        model: Option<String>,
        effort: Option<String>,
    ) -> Result<ModeChange> {
        self.model = model;
        self.effort = effort;
        Ok(ModeChange::Applied)
    }

    fn set_fast(&mut self, fast: bool) -> Result<ModeChange> {
        self.fast = Some(fast);
        Ok(ModeChange::Applied)
    }

    fn compact(&mut self) -> Result<()> {
        self.request_acked(
            "thread/compact/start",
            json!({"threadId":self.thread_id()?}),
        )
    }

    fn usage(&self) -> Option<crate::proc::JobUsage> {
        self.process.lock().ok()?.as_ref()?.usage()
    }

    fn killer(&self) -> Option<ProcessKiller> {
        self.process.lock().ok()?.as_ref().map(LineProcess::killer)
    }

    fn shutdown(&mut self) {
        #[cfg(test)]
        if self.process.lock().unwrap().is_none() {
            return;
        }
        self.process
            .lock()
            .unwrap()
            .as_mut()
            .expect("spawned process")
            .kill_tree();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rate_limit_read_reply_maps_to_rate_limit() {
        let mut st = CodexParseState {
            pending_rate_read: Some(3),
            ..Default::default()
        };
        let reply = json!({"id":3,"result":{"rateLimits":{"primary":{"windowDurationMins":300,"usedPercent":12,"resetsAt":0},"secondary":{"windowDurationMins":10080,"usedPercent":16,"resetsAt":1795162073}}}});
        let mut wrong_id = reply.clone();
        wrong_id["id"] = json!(4);
        assert!(parse_line(&wrong_id.to_string(), &mut st).is_empty());
        assert_eq!(st.pending_rate_read, Some(3));
        parse_line(r#"{"id":3,"result":{"turn":{"id":"t"}}}"#, &mut st);
        assert_eq!(st.active_turn.as_deref(), Some("t"));
        assert_eq!(st.pending_rate_read, Some(3));
        assert_eq!(
            parse_line(&reply.to_string(), &mut st),
            vec![
                Inbound::Event(AgentEvent::RateLimit {
                    window: "five_hour".into(),
                    used_percent: 12.0,
                    resets_at: Some("1970-01-01T00:00:00Z".into()),
                }),
                Inbound::Event(AgentEvent::RateLimit {
                    window: "seven_day".into(),
                    used_percent: 16.0,
                    resets_at: Some("2026-11-20T08:07:53Z".into()),
                }),
            ]
        );
        assert_eq!(st.pending_rate_read, None);
        assert!(parse_line(&reply.to_string(), &mut st).is_empty());
    }

    // S-SW-11: an API-key account is refused the rate-limit read at every start. The reply is known by its request id,
    // not its text (no recording of that text exists), and it is not the session's error.
    #[test]
    fn a_rate_limit_read_error_is_not_a_session_error() {
        let refusal = |id: u64| {
            json!({"id":id,"error":{"code":-32600,"message":"not available for API key accounts"}})
                .to_string()
        };
        let is_error = |out: &[Inbound]| {
            out.iter()
                .any(|i| matches!(i, Inbound::Event(AgentEvent::Error { .. })))
        };
        let mut st = CodexParseState {
            pending_rate_read: Some(3),
            ..Default::default()
        };
        assert!(!is_error(&parse_line(&refusal(3), &mut st)));
        assert_eq!(st.pending_rate_read, None);
        // An error on any other request stays the session's error.
        let mut st = CodexParseState {
            pending_rate_read: Some(3),
            ..Default::default()
        };
        assert!(is_error(&parse_line(&refusal(2), &mut st)));
        assert_eq!(st.pending_rate_read, Some(3));
    }

    // S-CH-19: only the reply to the thread request that names the thread it resumed is a missing conversation. Anything
    // looser would forget a conversation that still exists.
    #[test]
    fn codex_resume_of_a_missing_thread_is_named() {
        let reply = |id: u64, message: &str| {
            json!({"id":id,"error":{"code":-32600,"message":message}}).to_string()
        };
        let resuming = |thread: Option<&str>| CodexParseState {
            pending_thread: Some((2, thread.map(Into::into))),
            ..Default::default()
        };
        for message in [
            "no rollout found for thread id t-1",
            "failed to load rollout: no rollout found for thread id t-1",
        ] {
            let mut st = resuming(Some("t-1"));
            assert_eq!(
                parse_line(&reply(2, message), &mut st),
                vec![Inbound::Event(AgentEvent::ConversationMissing {
                    agent_ref: "t-1".into()
                })],
                "{message}"
            );
            assert_eq!(st.pending_thread, None);
        }
        // A new thread (nothing resumed), another thread, other words, another request, or no thread request: an Error.
        for (mut st, id, message) in [
            (resuming(None), 2, "no rollout found for thread id t-1"),
            (
                resuming(Some("t-1")),
                2,
                "no rollout found for thread id t-12",
            ),
            (
                resuming(Some("t-1")),
                2,
                "no rollout found for thread id xt-1",
            ),
            (resuming(Some("t-1")), 2, "thread t-1 is archived"),
            (
                resuming(Some("t-1")),
                4,
                "no rollout found for thread id t-1",
            ),
            (
                CodexParseState::default(),
                2,
                "no rollout found for thread id t-1",
            ),
        ] {
            assert_eq!(
                parse_line(&reply(id, message), &mut st),
                vec![Inbound::Event(AgentEvent::Error {
                    message: message.into()
                })],
                "{id} {message}"
            );
        }
    }

    fn replay(name: &str, st: &mut CodexParseState) -> Vec<Inbound> {
        cli_to_host(name)
            .iter()
            .flat_map(|line| parse_line(line, st))
            .collect()
    }

    const CODEX_SUBAGENT: &str = "codex-subagent.jsonl";

    // S-VI-15
    #[test]
    fn codex_collab_call_starts_a_task() {
        let events = replay(CODEX_SUBAGENT, &mut Default::default());
        let legacy_starts: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Inbound::Event(AgentEvent::TaskStarted {
                    id,
                    description,
                    agent_type,
                    background,
                }) if id.starts_with("legacy-") => Some((
                    id.as_str(),
                    description.as_str(),
                    agent_type.as_deref(),
                    *background,
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            legacy_starts,
            [
                (
                    "legacy-thread-2",
                    "Name the first vowel using no tools.",
                    Some("Codex"),
                    false
                ),
                (
                    "legacy-thread-3",
                    "Answer 11 + 7 using no tools.",
                    Some("Codex"),
                    false
                ),
            ]
        );
    }

    // S-VI-15
    #[test]
    fn codex_subagent_activity_maps_steps() {
        let events = replay(CODEX_SUBAGENT, &mut Default::default());
        assert!(events.contains(&Inbound::Event(AgentEvent::TaskStep {
            task_id: "thread-2".into(),
            id: "item-3".into(),
            tool: None,
            text: "/root/agent-1".into(),
            ok: None,
            model: Some("gpt-6-luna".into()),
        })));
        assert!(events.contains(&Inbound::Event(AgentEvent::TaskStep {
            task_id: "thread-2".into(),
            id: "item-4".into(),
            tool: None,
            text: "18".into(),
            ok: None,
            model: None,
        })));
        assert!(events.contains(&Inbound::Event(AgentEvent::TaskProgress {
            id: "thread-2".into(),
            description: "18".into(),
            usage: Some(crate::agents::event::TaskUsage {
                total_tokens: Some(29235),
                tool_uses: None,
                duration_ms: None,
            }),
            last_tool: None,
        })));
        let starts: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Inbound::Event(AgentEvent::TaskStarted {
                    id, description, ..
                }) if id.starts_with("thread-") => Some((id.as_str(), description.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(starts, [("thread-2", "agent-1"), ("thread-3", "agent-2")]);
        assert!(!events.iter().any(|event| matches!(
            event,
            Inbound::Event(AgentEvent::AssistantText { text, .. }) if text == "18" || text == "A"
        )));
    }

    // S-VI-15
    #[test]
    fn codex_subagent_end_maps_status() {
        use crate::agents::event::TaskStatus;

        for (status, expected) in [
            ("completed", TaskStatus::Completed),
            ("failed", TaskStatus::Failed),
            ("interrupted", TaskStatus::Stopped),
        ] {
            let mut st = CodexParseState::default();
            let mut events = Vec::new();
            let mut child_end = None;
            for line in cli_to_host(CODEX_SUBAGENT) {
                let mut frame: Value = serde_json::from_str(&line).unwrap();
                let child = frame["params"]["threadId"] == "thread-2";
                if child && frame["method"] == "turn/completed" {
                    frame["params"]["turn"]["status"] = json!(status);
                    child_end = Some(frame);
                    continue;
                }
                events.extend(parse_line(&frame.to_string(), &mut st));
                if child {
                    assert_eq!(st.active_turn.as_deref(), Some("turn-1"));
                }
                let item = &frame["params"]["item"];
                if frame["method"] == "item/completed"
                    && item["kind"] == "completed"
                    && item["agentThreadId"] == "thread-2"
                {
                    events.extend(parse_line(&child_end.take().unwrap().to_string(), &mut st));
                }
            }
            let ends: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    Inbound::Event(AgentEvent::TaskFinished {
                        id, status, usage, ..
                    }) if id == "thread-2" => {
                        Some((status.clone(), usage.as_ref().unwrap().duration_ms))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(ends, [(expected, Some(3187))]);
            assert_eq!(
                events
                    .iter()
                    .filter(|event| matches!(
                        event,
                        Inbound::Event(AgentEvent::TurnCompleted { .. })
                    ))
                    .count(),
                2
            );
        }
    }

    // S-VI-15
    #[test]
    fn codex_subagent_followup_reports_second_child_turn() {
        let mut st = CodexParseState::default();
        for line in cli_to_host(CODEX_SUBAGENT) {
            parse_line(&line, &mut st);
            let frame: Value = serde_json::from_str(&line).unwrap();
            if frame["method"] == "turn/completed" && frame["params"]["threadId"] == "thread-2" {
                break;
            }
        }
        let started = parse_line(
            r#"{"method":"turn/started","params":{"threadId":"thread-2","turn":{"id":"followup"}}}"#,
            &mut st,
        );
        assert!(matches!(
            started.as_slice(),
            [Inbound::Event(AgentEvent::TaskStarted { id, .. })] if id == "thread-2:followup"
        ));
        let progress = parse_line(
            r#"{"method":"thread/tokenUsage/updated","params":{"threadId":"thread-2","turnId":"followup","tokenUsage":{"total":{"totalTokens":29245}}}}"#,
            &mut st,
        );
        assert!(matches!(
            progress.as_slice(),
            [Inbound::Event(AgentEvent::TaskProgress { id, description, usage: Some(usage), .. })]
                if id == "thread-2:followup" && description.is_empty() && usage.total_tokens == Some(10)
        ));
    }

    // S-VI-15
    #[test]
    fn codex_child_file_change_is_only_a_task_step() {
        let mut st = CodexParseState::default();
        let mut events = Vec::new();
        for line in cli_to_host(CODEX_SUBAGENT) {
            events.extend(parse_line(&line, &mut st));
            let frame: Value = serde_json::from_str(&line).unwrap();
            if frame["method"] == "turn/started" && frame["params"]["threadId"] == "thread-2" {
                for (method, status) in [
                    ("item/started", "inProgress"),
                    ("item/completed", "completed"),
                ] {
                    let child = json!({"method": method, "params": {"threadId": "thread-2", "turnId": "turn-2",
                        "item": {"type": "fileChange", "id": "child-edit", "status": status,
                            "changes": [{"path": "notes.txt", "kind": {"type": "add"}, "diff": "+18"}]}}});
                    events.extend(parse_line(&child.to_string(), &mut st));
                }
            }
        }
        assert!(events.contains(&Inbound::Event(AgentEvent::TaskStep {
            task_id: "thread-2".into(),
            id: "child-edit".into(),
            tool: Some("Edit".into()),
            text: "notes.txt".into(),
            ok: Some(true),
            model: None,
        })));
        assert!(!events
            .iter()
            .any(|event| matches!(event, Inbound::Event(AgentEvent::FileChanged { .. }))));
    }

    // S-VI-15
    #[test]
    fn codex_parent_turn_end_finishes_pending_children() {
        use crate::agents::event::TaskStatus;

        let mut st = CodexParseState::default();
        let mut finished = Vec::new();
        for line in cli_to_host(CODEX_SUBAGENT) {
            let mut frame: Value = serde_json::from_str(&line).unwrap();
            let thread = frame["params"]["threadId"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            // The child's own end never arrives; its status comes from the parent's activity or wait states.
            if frame["method"] == "turn/completed"
                && ["thread-2", "legacy-thread-2"].contains(&thread.as_str())
            {
                continue;
            }
            let item = &mut frame["params"]["item"];
            if item["agentThreadId"] == "thread-2" && item["kind"] == "completed" {
                item["kind"] = json!("interrupted");
            }
            if item["tool"] == "wait" {
                if let Some(state) = item["agentsStates"].get_mut("legacy-thread-2") {
                    state["status"] = json!("failed");
                }
            }
            for event in parse_line(&frame.to_string(), &mut st) {
                if let Inbound::Event(AgentEvent::TaskFinished {
                    id,
                    status,
                    summary,
                    ..
                }) = event
                {
                    finished.push((thread.clone(), id, status, summary));
                }
            }
        }
        let row = |thread: &str, id: &str, status, summary: Option<&str>| {
            (
                thread.to_owned(),
                id.to_owned(),
                status,
                summary.map(str::to_owned),
            )
        };
        assert_eq!(
            finished,
            [
                row("thread-3", "thread-3", TaskStatus::Completed, None),
                row("thread-1", "thread-2", TaskStatus::Stopped, None),
                row(
                    "legacy-thread-3",
                    "legacy-thread-3",
                    TaskStatus::Completed,
                    None
                ),
                row(
                    "legacy-thread-1",
                    "legacy-thread-2",
                    TaskStatus::Failed,
                    Some("A")
                ),
            ]
        );
    }

    // S-CX-2: an acknowledged RPC and a started item do not yet mean context was compacted.
    #[test]
    fn codex_compaction_fixture_notices_only_the_completed_item() {
        let mut state = CodexParseState::default();
        let messages = cli_to_host("codex-compact.jsonl");
        for message in &messages[..3] {
            assert!(parse_line(message, &mut state).is_empty());
        }
        assert_eq!(
            parse_line(&messages[3], &mut state),
            vec![Inbound::Event(AgentEvent::Notice {
                text: "notice.codex_context_compacted".into(),
            })]
        );
        assert!(matches!(
            parse_line(&messages[4], &mut state).as_slice(),
            [Inbound::Event(AgentEvent::TurnCompleted { .. })]
        ));
    }
    #[test]
    fn replay_deny() {
        let all = replay("codex-deny.jsonl", &mut Default::default());
        let ask = all
            .iter()
            .position(|i| matches!(i, Inbound::PermissionAsk { .. }))
            .unwrap();
        assert!(!all[ask..]
            .iter()
            .any(|i| matches!(i, Inbound::Event(AgentEvent::FileChanged { .. }))));
    }
    #[test]
    fn replay_interrupt() {
        let mut st = Default::default();
        assert!(matches!(
            replay("codex-interrupt.jsonl", &mut st).last(),
            Some(Inbound::Event(AgentEvent::TurnCompleted { .. }))
        ));
        assert!(st.active_turn.is_none());
    }
    #[test]
    fn replay_steer() {
        assert!(!replay("codex-steer.jsonl", &mut Default::default())
            .iter()
            .any(|i| matches!(i, Inbound::Event(AgentEvent::Error { .. }))));
    }
    #[test]
    fn new_turn_resets_usage() {
        let mut st = Default::default();
        replay(F, &mut st);
        parse_line(
            r#"{"method":"turn/started","params":{"turn":{"id":"next"}}}"#,
            &mut st,
        );
        assert_eq!(
            parse_line(
                r#"{"method":"turn/completed","params":{"turn":{"id":"next"}}}"#,
                &mut st
            ),
            vec![Inbound::Event(AgentEvent::TurnCompleted {
                duration_ms: None,
                input_tokens: Some(0),
                output_tokens: Some(0),
                cost_usd: None
            })]
        );
    }
    #[test]
    fn user_input_keeps_unicode_and_attachments() {
        use crate::agents::Attachment;
        let atts = [
            Attachment::Image {
                path: "C:/work/a.png".into(),
                media_type: "image/png",
            },
            Attachment::File {
                path: "C:/work/n.md".into(),
            },
        ];
        assert_eq!(
            user_input("Sửa lỗi", &atts),
            json!([{"type":"text","text":"Sửa lỗi\n@C:/work/n.md","text_elements":[]},{"type":"localImage","path":"C:/work/a.png"}])
        );
    }
    #[test]
    fn string_ids_and_unknown_items() {
        let out = parse_line(
            r#"{"id":"request-x","method":"item/fileChange/requestApproval","params":{"itemId":"missing","reason":"why"}}"#,
            &mut Default::default(),
        );
        assert_eq!(
            out,
            vec![Inbound::PermissionAsk {
                request_id: "request-x".into(),
                tool: "Edit".into(),
                input: json!({"itemId":"missing","reason":"why"}),
                choices: vec![]
            }]
        );
    }
    #[test]
    fn deltas_reasoning_errors_and_secondary_window() {
        let mut st = Default::default();
        assert_eq!(
            parse_line(
                r#"{"method":"item/agentMessage/delta","params":{"itemId":"m","delta":"hi"}}"#,
                &mut st
            ),
            vec![Inbound::Event(AgentEvent::AssistantDelta {
                id: "m".into(),
                delta: "hi".into()
            })]
        );
        assert_eq!(
            parse_line(
                r#"{"method":"item/completed","params":{"item":{"type":"reasoning","id":"r","summary":[{"text":"thought"}]}}}"#,
                &mut st
            ),
            vec![Inbound::Event(AgentEvent::Thinking {
                id: "r".into(),
                summary: Some("thought".into())
            })]
        );
        assert_eq!(
            parse_line(r#"{"method":"error","params":{"message":"bad"}}"#, &mut st),
            vec![Inbound::Event(AgentEvent::Error {
                message: "bad".into()
            })]
        );
        assert_eq!(
            parse_line(
                r#"{"method":"account/rateLimits/updated","params":{"rateLimits":{"primary":null,"secondary":{"windowDurationMins":300,"usedPercent":12,"resetsAt":0}}}}"#,
                &mut st
            ),
            vec![Inbound::Event(AgentEvent::RateLimit {
                window: "five_hour".into(),
                used_percent: 12.0,
                resets_at: Some("1970-01-01T00:00:00Z".into())
            })]
        );
    }
    use super::*;
    use crate::agents::{
        event::AgentEvent,
        fixtures::{cli_to_host, host_to_cli, kind_name, CODEX_LIMIT_MODEL, CODEX_LIMIT_REACHED},
        Inbound,
    };
    use serde_json::{json, Value};
    const F: &str = "codex-app-server-turn.jsonl";
    #[test]
    fn replay_permission_turn() {
        let mut st = CodexParseState::default();
        let all: Vec<Inbound> = cli_to_host(F)
            .iter()
            .flat_map(|l| parse_line(l, &mut st))
            .collect();
        let kinds: Vec<&str> = all.iter().map(kind_name).collect(); // same helper as M4-T03 (move it to fixtures.rs)
        assert_eq!(
            kinds,
            [
                "session_started",
                "thinking",
                "permission_ask",
                "file_changed",
                "context_usage",
                "rate_limit",
                "context_usage",
                "rate_limit",
                "turn_completed"
            ]
        );
        assert_eq!(
            all[0],
            Inbound::Event(AgentEvent::SessionStarted {
                agent_ref: "01a1e4aa-a550-7443-916f-f463151a6e61".into(),
                model: Some("gpt-6.1-sol".into()),
                run_id: None,
            })
        );
        assert!(
            matches!(&all[1], Inbound::Event(AgentEvent::Thinking { id, summary: None }) if id == "rs_0317081b808786f0016afb0d007ba087d0b51a75f8b992d353")
        );
        match &all[2] {
            Inbound::PermissionAsk {
                request_id,
                tool,
                input,
                ..
            } => {
                assert_eq!(request_id, "0");
                assert_eq!(tool, "Edit");
                assert_eq!(input["changes"][0]["path"], "C:\\work\\hello2.txt");
            }
            _ => panic!(),
        }
        assert_eq!(
            all[3],
            Inbound::Event(AgentEvent::FileChanged {
                id: "exec-abe536e5-95e5-4f58-8951-24270d8f4bcb:0".into(),
                path: "C:\\work\\hello2.txt".into(),
                kind: "add".into(),
                diff: Some("hi\n".into())
            })
        );
        assert_eq!(
            all[5],
            Inbound::Event(AgentEvent::RateLimit {
                window: "seven_day".into(),
                used_percent: 16.0,
                resets_at: Some("2026-11-20T08:07:53Z".into())
            })
        );
        assert!(st.active_turn.is_none());
        assert_eq!(
            st.thread_id.as_deref(),
            Some("01a1e4aa-a550-7443-916f-f463151a6e61")
        );
    }

    // S-CX-1: the ring shows the latest response against the window, not the thread's running total.
    #[test]
    fn context_usage_tracks_latest_response_instead_of_cumulative_total() {
        let mut st = CodexParseState::default();
        let readings: Vec<_> = cli_to_host(F)
            .iter()
            .flat_map(|line| parse_line(line, &mut st))
            .filter_map(|message| match message {
                Inbound::Event(AgentEvent::ContextUsage {
                    used_tokens,
                    max_tokens,
                    ..
                }) => Some((used_tokens, max_tokens)),
                _ => None,
            })
            .collect();
        assert_eq!(readings, [(24836, 237500), (24864, 237500)]);
    }

    // S-CX-1
    #[test]
    fn cumulative_count_alone_does_not_produce_context_usage() {
        let notification = json!({"method":"thread/tokenUsage/updated","params":{"tokenUsage":{
            "total":{"totalTokens":84000},"modelContextWindow":200000
        }}});
        assert!(parse_line(&notification.to_string(), &mut Default::default()).is_empty());
    }

    #[test]
    fn turn_completed_sums_last_usage() {
        let mut st = CodexParseState::default();
        let last = cli_to_host(F)
            .iter()
            .flat_map(|l| parse_line(l, &mut st))
            .last()
            .unwrap();
        assert_eq!(
            last,
            Inbound::Event(AgentEvent::TurnCompleted {
                duration_ms: Some(17066),
                input_tokens: Some(49651),
                output_tokens: Some(49),
                cost_usd: None
            })
        );
    }
    #[test]
    fn active_turn_tracks_reply_and_started() {
        let mut st = CodexParseState::default();
        let l = cli_to_host(F);
        for x in &l[..5] {
            parse_line(x, &mut st);
        } // cli->host rows up to and including file row 8 (turn reply)
        assert_eq!(
            st.active_turn.as_deref(),
            Some("01a1e4aa-a70e-7f30-8ca8-309423937ee3")
        );
        parse_line(
            r#"{"method":"turn/started","params":{"turn":{"id":"next"}}}"#,
            &mut st,
        );
        assert_eq!(st.active_turn.as_deref(), Some("next"));
    }
    #[test]
    fn errors_never_have_empty_messages_and_retry_is_not_an_error() {
        let mut st = CodexParseState::default();
        let ev = parse_line(
            r#"{"method":"turn/completed","params":{"turn":{"status":"failed","error":null}}}"#,
            &mut st,
        );
        // C5: without text from the CLI the error carries a key the UI translates, never an English sentence of ours.
        assert!(ev.contains(&Inbound::Event(AgentEvent::Error {
            message: "notice.agent_error".into()
        })));
        let ev = parse_line(
            r#"{"method":"error","params":{"willRetry":true,"error":{"message":"overloaded"}}}"#,
            &mut st,
        );
        assert!(ev.is_empty());
    }
    #[test]
    fn empty_agent_message_and_noise_are_ignored() {
        let mut st = CodexParseState::default();
        for l in [
            "",
            "nope",
            r#"{"method":"thread/status/changed","params":{}}"#,
            r#"{"method":"account/updated","params":{}}"#,
            r#"{"method":"mcpServer/startupStatus/updated","params":{}}"#,
            r#"{"method":"item/completed","params":{"item":{"type":"agentMessage","id":"m","text":""}}}"#,
        ] {
            assert!(parse_line(l, &mut st).is_empty(), "{l}");
        }
    }
    #[test]
    fn unknown_server_request_gets_error_reply() {
        let mut st = CodexParseState::default();
        let out = parse_line(
            r#"{"id":7,"method":"item/permissions/requestApproval","params":{}}"#,
            &mut st,
        );
        assert_eq!(st.reject_now, vec!["7".to_string()]);
        assert_eq!(
            out,
            vec![Inbound::Event(AgentEvent::Notice {
                text: "notice.codex_permissions_unsupported".into()
            })]
        );
        parse_line(
            r#"{"id":8,"method":"some/new/request","params":{}}"#,
            &mut st,
        );
        assert_eq!(st.reject_now, vec!["7".to_string(), "8".to_string()]);
    }
    #[test]
    fn error_reply_becomes_error_event() {
        let out = parse_line(
            r#"{"id":4,"error":{"code":-32600,"message":"thread not found"}}"#,
            &mut Default::default(),
        );
        assert_eq!(
            out,
            vec![Inbound::Event(AgentEvent::Error {
                message: "thread not found".into()
            })]
        );
    }
    #[test]
    fn command_execution_maps_to_bash_tool() {
        let mut st = CodexParseState::default();
        let s = parse_line(
            r#"{"method":"item/started","params":{"item":{"type":"commandExecution","id":"c1","command":"dir"}}}"#,
            &mut st,
        );
        assert_eq!(
            s,
            vec![Inbound::Event(AgentEvent::ToolStarted {
                id: "c1".into(),
                name: "Bash".into(),
                input: json!({"command":"dir"})
            })]
        );
        let a = parse_line(
            r#"{"id":1,"method":"item/commandExecution/requestApproval","params":{"itemId":"c1"}}"#,
            &mut st,
        );
        assert!(
            matches!(&a[0], Inbound::PermissionAsk { tool, input, .. } if tool == "Bash" && input["command"] == "dir")
        );
        let f = parse_line(
            r#"{"method":"item/completed","params":{"item":{"type":"commandExecution","id":"c1","command":"dir","exitCode":1,"aggregatedOutput":"x"}}}"#,
            &mut st,
        );
        assert_eq!(
            f,
            vec![Inbound::Event(AgentEvent::ToolFinished {
                id: "c1".into(),
                ok: false,
                output_preview: "x".into()
            })]
        );
    }
    #[test]
    fn failed_turn_adds_error() {
        let out = parse_line(
            r#"{"method":"turn/completed","params":{"turn":{"id":"t","status":"failed","error":{"message":"quota"},"durationMs":5}}}"#,
            &mut Default::default(),
        );
        assert!(
            matches!(out.last(), Some(Inbound::Event(AgentEvent::Error { message })) if message == "quota")
        );
    }
    #[test]
    fn encoders_match_fixture() {
        let h = host_to_cli(F);
        let j = |s: String| serde_json::from_str::<Value>(&s).unwrap();
        assert_eq!(j(encode_notification("initialized")), h[1]);
        assert_eq!(j(encode_response("0", json!({"decision":"accept"}))), h[4]);
        assert_eq!(
            j(encode_request(
                3,
                "turn/start",
                json!({"threadId":"01a1e4aa-a550-7443-916f-f463151a6e61",
        "input": user_input("Create a file named hello2.txt containing the word hi. Do nothing else.", &[])})
            )),
            h[3]
        );
        assert_eq!(j(encode_error("7", -32601, "no"))["id"], json!(7));
        assert_eq!(j(encode_response("abc", json!({})))["id"], json!("abc"));
    }
    #[test]
    fn window_names() {
        assert_eq!(window_name(300), "five_hour");
        assert_eq!(window_name(10080), "seven_day");
        assert_eq!(window_name(60), "60m");
    }

    fn colour_question() -> AskQuestion {
        AskQuestion {
            header: "Colour".into(),
            question: "Which colour?".into(),
            options: vec![
                crate::agents::event::AskOption {
                    label: "Red".into(),
                    description: "Choose Red.".into(),
                },
                crate::agents::event::AskOption {
                    label: "Blue".into(),
                    description: "Choose Blue.".into(),
                },
            ],
            multi_select: false,
            allow_other: true,
            secret: false,
        }
    }
    // S-CH-11
    #[test]
    fn request_user_input_becomes_a_question() {
        let mut st = CodexParseState::default();
        let all = replay("codex-question.jsonl", &mut st);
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
        assert_eq!(asked[0].0, "0", "the request id is the JSON-RPC id");
        assert_eq!(asked[0].1, &vec![colour_question()]);
        assert!(st.reject_now.is_empty(), "it is not rejected any more");
    }
    // S-CH-11
    #[test]
    fn the_answer_is_what_the_recording_sent() {
        let sent = host_to_cli("codex-question.jsonl")
            .into_iter()
            .find(|v| v["result"]["answers"].is_object())
            .expect("the recording holds the answer");
        let encoded =
            encode_question_answer("0", &["colour".to_string()], Some(&[vec!["Red".into()]]));
        assert_eq!(serde_json::from_str::<Value>(&encoded).unwrap(), sent);
    }
    // S-CH-11
    #[test]
    fn a_picked_label_and_a_typed_text_both_go_in_the_answers_of_that_question() {
        let sent: Value = serde_json::from_str(&encode_question_answer(
            "9",
            &["a".to_string(), "b".to_string()],
            Some(&[vec!["Red".into(), "my own".into()], vec!["x".into()]]),
        ))
        .unwrap();
        assert_eq!(sent["id"], json!(9));
        assert_eq!(
            sent["result"],
            json!({"answers":{"a":{"answers":["Red","my own"]},"b":{"answers":["x"]}}})
        );
    }
    // S-CH-11
    #[test]
    fn refusing_a_question_is_an_error_reply_not_an_empty_answer() {
        let sent: Value =
            serde_json::from_str(&encode_question_answer("0", &["colour".to_string()], None))
                .unwrap();
        assert_eq!(sent["id"], json!(0));
        assert!(sent.get("result").is_none(), "{sent}");
        assert_eq!(sent["error"]["message"], "The user declined to answer.");
    }
    // S-CH-11
    #[test]
    fn an_mcp_elicitation_is_declined_and_noticed_instead_of_left_hanging() {
        // Shape from the generated schema (McpServerElicitationRequestParams, mode "form"): not recorded, no MCP server asks on its own.
        let line = json!({"jsonrpc":"2.0","id":7,"method":"mcpServer/elicitation/request","params":{
            "threadId":"t","turnId":null,"serverName":"docs","mode":"form","_meta":null,
            "message":"Which workspace?","requestedSchema":{"type":"object","properties":{"ws":{"type":"string"}}}}})
        .to_string();
        let mut st = CodexParseState::default();
        assert_eq!(
            parse_line(&line, &mut st),
            vec![Inbound::Event(AgentEvent::Notice {
                text: "notice.codex_elicitation_declined".into()
            })]
        );
        assert_eq!(st.decline_now, vec!["7".to_string()]);
        assert!(st.reject_now.is_empty());
        let reply: Value = serde_json::from_str(&encode_elicitation_decline("7")).unwrap();
        assert_eq!(reply["id"], json!(7));
        assert_eq!(
            reply["result"],
            json!({"action":"decline","content":null,"_meta":null})
        );
    }
    // S-PM-1
    #[test]
    fn each_mode_is_an_approval_policy_and_a_sandbox() {
        assert_eq!(
            thread_policy(PermissionMode::Ask),
            json!({"approvalPolicy":"untrusted","sandbox":"workspace-write"})
        );
        assert_eq!(
            thread_policy(PermissionMode::AcceptEdits),
            json!({"approvalPolicy":"on-request","sandbox":"workspace-write"})
        );
        assert_eq!(
            thread_policy(PermissionMode::Bypass),
            json!({"approvalPolicy":"never","sandbox":"danger-full-access"})
        );
        assert_eq!(
            turn_policy(PermissionMode::Bypass),
            json!({"approvalPolicy":"never","sandboxPolicy":{"type":"dangerFullAccess"}})
        );
        // Codex has no plan mode here: the mode falls back to what asks the most, never to something looser
        assert_eq!(
            thread_policy(PermissionMode::Plan),
            thread_policy(PermissionMode::Ask)
        );
        assert_eq!(
            turn_policy(PermissionMode::Plan),
            turn_policy(PermissionMode::Ask)
        );
    }
    // S-PM-1
    #[test]
    fn the_thread_and_the_turns_carry_the_policy_as_the_recording_did() {
        let rows = host_to_cli("codex-mode.jsonl");
        let thread = rows.iter().find(|m| m["method"] == "thread/start").unwrap();
        for (key, value) in thread_policy(PermissionMode::Ask).as_object().unwrap() {
            assert_eq!(&thread["params"][key], value, "thread/start {key}");
        }
        let turns: Vec<&Value> = rows
            .iter()
            .filter(|m| m["method"] == "turn/start")
            .collect();
        assert_eq!(turns.len(), 2);
        for (turn, mode) in turns
            .iter()
            .zip([PermissionMode::Bypass, PermissionMode::Ask])
        {
            for (key, value) in turn_policy(mode).as_object().unwrap() {
                assert_eq!(
                    &turn["params"][key], value,
                    "turn/start {key} under {mode:?}"
                );
            }
        }
    }
    // S-PM-1
    #[test]
    fn nothing_is_asked_under_never_and_the_next_turn_asks_again() {
        let all = replay("codex-mode.jsonl", &mut Default::default());
        let at = |f: fn(&Inbound) -> bool| -> Vec<usize> {
            all.iter()
                .enumerate()
                .filter(|(_, i)| f(i))
                .map(|(n, _)| n)
                .collect()
        };
        let asks = at(|i| matches!(i, Inbound::PermissionAsk { .. }));
        let done = at(|i| matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. })));
        assert_eq!(done.len(), 2);
        assert_eq!(asks.len(), 1, "one approval in the whole run");
        assert!(
            done[0] < asks[0] && asks[0] < done[1],
            "it belongs to the second turn"
        );
    }

    // S-UB-5: the stdin write of a turn reports what became of it. A pipe that is closed when the writer thread gets to the
    // line is not a delivered task, and nothing of it went out.
    #[test]
    fn a_turn_the_pipe_refuses_is_an_error_and_unsent() {
        let mut handle = CodexHandle::test_with_broken_input_pipe();
        let mut asked = 0;
        let result = handle.send_gated("task", &[], false, &mut || {
            asked += 1;
            Ok(())
        });
        assert_eq!(asked, 1);
        let error = result.expect_err("the pipe was closed: the task was not delivered");
        assert!(crate::agents::is_unsent(&error), "{error}");
    }

    fn limit_events(name: &str) -> Vec<AgentEvent> {
        replay(name, &mut CodexParseState::default())
            .into_iter()
            .filter_map(|inbound| match inbound {
                Inbound::Event(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    /// The CLI's words in `codex-limit-reached.jsonl`'s failed turn.
    const REACHED_TEXT: &str = "You've hit your usage limit. Upgrade to Pro (https://chatgpt.com/explore/pro), visit https://chatgpt.com/settings/usage to purchase more credits or try again at 2:30 PM.";

    fn failed_turn(info: Value) -> String {
        json!({"method":"turn/completed","params":{"turn":{"id":"t","status":"failed",
            "error":{"message":"You've hit your usage limit.","codexErrorInfo":info},"durationMs":5}}})
        .to_string()
    }

    // S-CH-20: a failed turn says so right before its `TurnCompleted`, so the queue is held before the turn's end would
    // send it. A limited, an interrupted or a good turn does not.
    #[test]
    fn codex_failed_turn_says_so_before_it_ends() {
        let failed = parse_line(
            r#"{"method":"turn/completed","params":{"turn":{"id":"t","status":"failed","error":{"message":"quota"},"durationMs":5}}}"#,
            &mut CodexParseState::default(),
        );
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
        let interrupted = cli_to_host("codex-interrupt.jsonl")
            .into_iter()
            .find(|line| line.contains("turn/completed"))
            .expect("the recording ends its turn");
        for (name, line) in [
            ("limited", failed_turn(json!("usageLimitExceeded"))),
            ("interrupted", interrupted),
            (
                "success",
                r#"{"method":"turn/completed","params":{"turn":{"id":"t","status":"completed","error":null,"durationMs":5}}}"#.into(),
            ),
        ] {
            let out = parse_line(&line, &mut CodexParseState::default());
            assert!(
                out.iter()
                    .any(|i| matches!(i, Inbound::Event(AgentEvent::TurnCompleted { .. }))),
                "{name}"
            );
            assert!(!out.contains(&Inbound::TurnFailed), "{name}: {out:?}");
        }
    }

    // S-SW-11
    #[test]
    fn codex_limit_reached_maps_to_limit_reached() {
        let events = limit_events(CODEX_LIMIT_REACHED);
        let at = events
            .iter()
            .position(|e| matches!(e, AgentEvent::LimitReached { .. }))
            .expect("the failed turn ends as a limit");
        // The window at 100 % gives the window and the reset; the account's bucket names no model.
        assert_eq!(
            events[at],
            AgentEvent::LimitReached {
                window: Some("five_hour".into()),
                model: None,
                resets_at: Some("2026-11-20T07:30:00Z".into()),
                message: Some(REACHED_TEXT.into()),
            }
        );
        assert!(matches!(
            events.get(at + 1),
            Some(AgentEvent::TurnCompleted { .. })
        ));
        assert!(!events.iter().any(|e| matches!(e, AgentEvent::Error { .. })));
        // The account's windows still reach the status bar.
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, AgentEvent::RateLimit { .. }))
                .count(),
            2
        );
        // No snapshot kept: the limit has no window, reset or model.
        let mut st = CodexParseState::default();
        assert_eq!(
            parse_line(&failed_turn(json!("usageLimitExceeded")), &mut st).first(),
            Some(&Inbound::Event(AgentEvent::LimitReached {
                window: None,
                model: None,
                resets_at: None,
                message: Some("You've hit your usage limit.".into()),
            }))
        );
    }

    // S-SW-11: the limit keeps the CLI's own words, from the turn's error (the `error` notification before it stays
    // silent).
    #[test]
    fn codex_limit_keeps_the_cli_text() {
        let message = limit_events(CODEX_LIMIT_REACHED)
            .into_iter()
            .find_map(|e| match e {
                AgentEvent::LimitReached { message, .. } => message,
                _ => None,
            })
            .expect("the limit carries the CLI's text");
        assert!(
            message.starts_with("You've hit your usage limit"),
            "{message}"
        );
    }

    // S-SW-11
    #[test]
    fn codex_limit_model_specific() {
        let events = limit_events(CODEX_LIMIT_MODEL);
        assert!(events.contains(&AgentEvent::LimitReached {
            window: Some("seven_day".into()),
            model: Some("gpt-6.1-sol".into()),
            resets_at: Some("2026-11-24T18:30:00Z".into()),
            message: Some(
                "You've hit your usage limit for GPT-6.1-Sol. Switch to another model now, or try again at Nov 25, 1:30 AM."
                    .into()
            ),
        }));
        // A per-model bucket is not the account's window: it does not reach the status bar.
        assert!(!events
            .iter()
            .any(|e| matches!(e, AgentEvent::RateLimit { .. })));
        // Credits and spend caps have no reset time; the account's bucket and a bucket without a slug name no model.
        for (snapshot, expected) in [
            (
                json!({"limitId":"codex","normalModelSlug":null,"rateLimitReachedType":"workspace_member_credits_depleted",
                    "primary":{"usedPercent":12,"windowDurationMins":300,"resetsAt":1_795_159_800_i64},"secondary":null}),
                (None, None::<&str>, None),
            ),
            (
                json!({"limitId":"codex_other","normalModelSlug":null,"rateLimitReachedType":"rate_limit_reached",
                    "primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":1_795_159_800_i64},"secondary":null}),
                (Some("five_hour"), None, Some("2026-11-20T07:30:00Z")),
            ),
            (
                json!({"limitId":null,"normalModelSlug":"gpt-6.1-sol","rateLimitReachedType":"rate_limit_reached",
                    "primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":1_795_159_800_i64},
                    "secondary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":1_795_545_000_i64}}),
                (Some("seven_day"), None, Some("2026-11-24T18:30:00Z")),
            ),
        ] {
            let mut st = CodexParseState::default();
            parse_line(
                &json!({"method":"account/rateLimits/updated","params":{"rateLimits":snapshot}})
                    .to_string(),
                &mut st,
            );
            let (window, model, resets_at) = expected;
            assert_eq!(
                parse_line(&failed_turn(json!("usageLimitExceeded")), &mut st).first(),
                Some(&Inbound::Event(AgentEvent::LimitReached {
                    window: window.map(Into::into),
                    model: model.map(Into::into),
                    resets_at: resets_at.map(Into::into),
                    message: Some("You've hit your usage limit.".into()),
                })),
                "{snapshot}"
            );
        }
        // A later snapshot from another bucket, or one without `rateLimitReachedType`, keeps the limit; the same
        // bucket no longer reached clears it.
        let update = |limits: Value| {
            json!({"method":"account/rateLimits/updated","params":{"rateLimits":limits}})
                .to_string()
        };
        let mut st = CodexParseState::default();
        replay(CODEX_LIMIT_MODEL, &mut st);
        for keeps in [
            json!({"limitId":"codex","rateLimitReachedType":null,"primary":null,"secondary":null}),
            json!({"limitId":"codex_gpt_6_1_sol","primary":{"usedPercent":40,"windowDurationMins":300,"resetsAt":1_795_159_800_i64}}),
        ] {
            parse_line(&update(keeps.clone()), &mut st);
            assert_eq!(
                parse_line(&failed_turn(json!("usageLimitExceeded")), &mut st).first(),
                Some(&Inbound::Event(AgentEvent::LimitReached {
                    window: Some("seven_day".into()),
                    model: Some("gpt-6.1-sol".into()),
                    resets_at: Some("2026-11-24T18:30:00Z".into()),
                    message: Some("You've hit your usage limit.".into()),
                })),
                "{keeps}"
            );
        }
        parse_line(
            &update(json!({"limitId":"codex_gpt_6_1_sol","rateLimitReachedType":null})),
            &mut st,
        );
        assert_eq!(
            parse_line(&failed_turn(json!("usageLimitExceeded")), &mut st).first(),
            Some(&Inbound::Event(AgentEvent::LimitReached {
                window: None,
                model: None,
                resets_at: None,
                message: Some("You've hit your usage limit.".into()),
            }))
        );
    }
}
