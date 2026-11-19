pub mod http;
pub mod launch;
pub mod mcp;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use crate::admit::QueueReason;
use crate::events::EventSink;
use crate::model::{AgentKind, Session};
use crate::projects::ProjectService;
use crate::sessions::runtime_chat::ChatRuntime;
use crate::sessions::SessionService;
use crate::settings::SettingsService;
use crate::{CoreError, Result};

use mcp::{CreateWorkerArgs, TeamOps};

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct QueuedWorker {
    pub queue_id: String,
    pub lead_id: String,
    pub handle: String,
    pub title: String,
    pub agent: AgentKind,
    pub edit: bool,
    pub position: u32,
    pub reason: QueueReason,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SpawnRequest {
    pub request_id: String,
    pub lead_id: String,
    pub title: String,
    pub agent: AgentKind,
    pub edit: bool,
    pub task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TeamView {
    pub lead_id: String,
    pub queued: Vec<QueuedWorker>,
    pub spawn_requests: Vec<SpawnRequest>,
    pub running: u32,
    pub per_session_limit: u32,
    #[ts(type = "number")]
    pub tokens_used: u64,
    #[ts(type = "number")]
    pub token_budget: u64,
    pub paused: bool,
}

pub struct TeamService;

fn not_yet() -> CoreError {
    CoreError::Invalid("not implemented".into())
}

impl TeamService {
    pub(crate) fn new(
        _data_dir: PathBuf,
        _sessions: Arc<SessionService>,
        _chat: Arc<ChatRuntime>,
        _projects: Arc<ProjectService>,
        _settings: Arc<SettingsService>,
        _sink: Arc<dyn EventSink>,
        _rt: tokio::runtime::Handle,
    ) -> Arc<TeamService> {
        Arc::new(TeamService)
    }
    pub fn is_listening(&self) -> bool {
        false
    }
    pub fn lead_launch(&self, _lead: &Session) -> Result<(Vec<String>, Vec<(String, String)>)> {
        Err(not_yet())
    }
    pub fn lead_exited(&self, _lead_id: &str) {}
    pub fn view(&self, _lead_id: &str) -> Result<TeamView> {
        Err(not_yet())
    }
    pub fn requests(&self) -> Vec<SpawnRequest> {
        Vec::new()
    }
    pub fn answer_spawn(&self, _request_id: &str, _allow: bool) -> Result<()> {
        Err(not_yet())
    }
    pub fn stop_all(&self, _lead_id: &str) -> Result<u32> {
        Err(not_yet())
    }
    pub fn tick(&self) -> Result<()> {
        Ok(())
    }
    pub fn shutdown(&self) {}
    pub fn set_confirm_wait(&self, _wait: Duration) {}
    pub fn set_tick_every(&self, _every: Duration) {}
}

impl TeamOps for TeamService {
    fn create_worker(&self, _lead_id: &str, _a: CreateWorkerArgs) -> Result<Value> {
        Err(not_yet())
    }
    fn send(&self, _lead_id: &str, _worker: &str, _text: &str) -> Result<Value> {
        Err(CoreError::Invalid("not available yet".into()))
    }
    fn wait(&self, _lead_id: &str, _worker: &str, _timeout_s: u64) -> Result<Value> {
        Err(CoreError::Invalid("not available yet".into()))
    }
    fn status(&self, _lead_id: &str) -> Result<Value> {
        Err(CoreError::Invalid("not available yet".into()))
    }
    fn stop(&self, _lead_id: &str, _worker: &str) -> Result<Value> {
        Err(not_yet())
    }
}
