use std::{collections::HashMap, sync::Arc};

use termplex_host::protocol::{ErrorKind, Message, TerminalInfo, TerminalState};

use super::{BindingPhase, HostBinding, HostBindings, HostClient, HostPaths};
use crate::Result;
use crate::{
    db::Db,
    model::{SessionMode, TabKind},
    sessions::{terminal::TerminalRuntime, SessionService},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostedRecovery {
    Attached,
    Exited,
    Unavailable,
}

#[derive(Clone)]
pub(crate) enum HostAccess {
    Live(Arc<HostClient>),
    Lost(u64),
    Unknown,
}

pub(crate) struct HostProcess {
    pub binding: HostBinding,
    pub client: Arc<HostClient>,
    pub info: TerminalInfo,
}

pub(crate) enum Adoption {
    Live(HostProcess),
    Exited,
    Unavailable,
}

pub(crate) fn reattach_bindings(
    db: &Db,
    sessions: &SessionService,
    runtime: &TerminalRuntime,
    bindings: Vec<HostBinding>,
) -> Result<HashMap<String, HostedRecovery>> {
    let mut outcomes = HashMap::new();
    if bindings.is_empty() {
        return Ok(outcomes);
    }
    let sessions_by_id: HashMap<_, _> = sessions
        .list()?
        .into_iter()
        .filter(|session| session.host_id == "local")
        .map(|session| (session.id.clone(), session))
        .collect();
    let tabs = crate::tabs::get(db)?
        .workspaces
        .into_iter()
        .flat_map(|workspace| workspace.tabs)
        .filter(|tab| tab.kind == TabKind::Terminal)
        .map(|tab| (tab.id.clone(), tab.session_id))
        .collect::<HashMap<_, _>>();
    let sink = Arc::downgrade(&sessions.event_sink());

    for binding in bindings {
        let key = &binding.key;
        if let Some(session) = sessions_by_id
            .get(key)
            .filter(|s| s.mode == SessionMode::Terminal)
        {
            let outcome = runtime
                .reattach_hosted(key, session)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "could not recover a hosted session");
                    HostedRecovery::Unavailable
                });
            outcomes.insert(key.clone(), outcome);
        } else if let Some(session) = key
            .strip_suffix(":shell")
            .and_then(|id| sessions_by_id.get(id))
            .filter(|s| s.mode == SessionMode::Chat)
        {
            if let Err(error) = runtime.reattach_hosted(key, session) {
                tracing::warn!(%error, "could not recover a hosted chat shell");
            }
        } else if let Some((tab, session)) = key.strip_prefix("tab:").and_then(|id| {
            tabs.get(id)
                .and_then(|owner| sessions_by_id.get(owner))
                .map(|session| (id, session))
        }) {
            if let Err(error) = runtime.reattach_hosted_tab(tab, session, sink.clone()) {
                tracing::warn!(%error, "could not recover a hosted terminal tab");
            }
        }
    }
    Ok(outcomes)
}

impl HostAccess {
    pub(crate) fn discover(paths: &HostPaths, bindings: &HostBindings) -> Result<Self> {
        let epoch = bindings.current_epoch()?;
        match HostClient::claim_host(paths, bindings, false) {
            Ok(Some(client)) => Ok(Self::Live(Arc::new(client))),
            Ok(None) => Ok(Self::Lost(epoch)),
            Err(error) => {
                tracing::debug!(%error, "could not access the existing terminal host");
                Ok(Self::Unknown)
            }
        }
    }

    pub(crate) fn recover(
        self,
        bindings: &HostBindings,
        mut binding: HostBinding,
    ) -> Result<Adoption> {
        use Adoption::{Exited, Live, Unavailable};

        if binding.phase == BindingPhase::Ended {
            return Ok(Exited);
        }
        let client = match self {
            Self::Live(client) => client,
            Self::Lost(epoch) if bindings.record_host_loss(epoch, &binding, false)? => {
                return Ok(Exited)
            }
            _ => return Ok(Unavailable),
        };
        let reply = match client.terminal(
            &binding.terminal,
            Message::CreateOrAttach {
                spec: None,
                attach_only: true,
            },
            Vec::new(),
        ) {
            Ok(reply) => reply,
            Err(_) => return Ok(Unavailable),
        };
        let info = match reply.header.message {
            Message::Attached {
                info,
                created: false,
            } if info.terminal == binding.terminal => Some(info),
            Message::Failure { error } if error.code == ErrorKind::Missing => None,
            Message::Refused {
                reason: ErrorKind::Missing,
            } => None,
            _ => return Ok(Unavailable),
        };
        binding.epoch = client.epoch();
        let running = info
            .as_ref()
            .is_some_and(|info| info.state != TerminalState::Exited);
        binding.phase = if running {
            BindingPhase::Attached
        } else {
            BindingPhase::Ended
        };
        if let Err(error) = bindings.put(&binding) {
            tracing::warn!(%error, "could not persist recovered terminal");
            return Ok(Unavailable);
        }
        if let Some(info) = info.filter(|_| running) {
            Ok(Live(HostProcess {
                binding,
                client,
                info,
            }))
        } else {
            Ok(Exited)
        }
    }

    pub(crate) fn forget_ended(self, bindings: &HostBindings, binding: &HostBinding) -> Result<()> {
        match self {
            Self::Live(client) => {
                let reply = client.terminal(&binding.terminal, Message::Forget, Vec::new())?;
                match &reply.header.message {
                    Message::Failure { error } if error.code == ErrorKind::Missing => {}
                    Message::Refused {
                        reason: ErrorKind::Missing,
                    } => {}
                    _ => super::expect_ok(reply)?,
                }
                bindings.remove(&binding.key, client.epoch())
            }
            Self::Lost(epoch) if bindings.record_host_loss(epoch, binding, true)? => Ok(()),
            _ => Err(super::unavailable()),
        }
    }
}
