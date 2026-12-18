use crate::model::{
    Host, HostKind, SshAction, SshCheck, SshDraft, SshEndpoint, SshFacts, SshProblem, SshStep,
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
enum AliasRoute {
    Simple(SshEndpoint),
    Configured,
}
trait SshRunner: Send + Sync {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn check_file(&self, path: &std::path::Path) -> Result<CheckedKey, SshProblem>;
    fn resolve_alias(&self, p: &PendingSshCheck, end: Instant) -> Result<AliasRoute, SshProblem>;
    fn reach_port(&self, p: &PendingSshCheck, end: Instant) -> Result<(), SshProblem>;
    fn scan_key(&self, p: &PendingSshCheck, end: Instant) -> Result<Vec<Candidate>, SshProblem>;
    fn login(&self, p: &PendingSshCheck, end: Instant) -> Result<(), SshProblem>;
    fn read_system(&self, p: &PendingSshCheck, end: Instant) -> Result<SshFacts, SshProblem>;
    fn find_tools(&self, p: &PendingSshCheck, end: Instant) -> Result<[bool; 3], SshProblem>;
    fn cancel(&self, p: &PendingSshCheck, _: Instant) {
        p.cancel.store(true, Ordering::Release)
    }
}

use super::{
    endpoint::normalize_endpoint,
    ssh_identity::{check_key_file, tool, CheckedKey},
    ssh_trust::{self, compare_host_key, pin_host_key, Candidate},
};
use std::{
    collections::HashMap,
    io::{Read, Write},
    sync::Mutex,
};
use SshProblem::{AliasUnresolved, Invalid, ProbeFailed, SaveFailed, Stale, Timeout, TrustFailed};
const BUDGET: Duration = Duration::from_secs(10);
const IDLE: Duration = Duration::from_secs(300);
#[derive(Copy, Clone, PartialEq, Eq)]
enum Stage {
    Next(SshStep),
    Trust,
    NeedsAgent,
    Ready,
    Configured,
}
impl Stage {
    fn step(self) -> SshStep {
        match self {
            Self::Next(step) => step,
            Self::Trust => SshStep::Fingerprint,
            Self::NeedsAgent => SshStep::Login,
            Self::Ready => SshStep::Tools,
            Self::Configured => SshStep::Port,
        }
    }
}
struct PendingSshCheck {
    id: String,
    host: Host,
    key: Option<CheckedKey>,
    trust: PathBuf,
    cancel: Arc<AtomicBool>,
    stage: Stage,
    selected: Option<Candidate>,
    facts: Option<SshFacts>,
    touched: Instant,
}
impl PendingSshCheck {
    fn ep(&self) -> Result<&SshEndpoint, SshProblem> {
        self.host.ssh_endpoint.as_ref().ok_or(Stale)
    }
    fn next(&mut self, step: SshStep) -> SshCheck {
        self.stage = Stage::Next(step);
        SshCheck::Next {
            id: self.id.clone(),
            step,
        }
    }
    fn active(&self, now: Instant, end: Instant) -> Result<(), SshProblem> {
        if self.cancel.load(Ordering::Acquire) {
            Err(Stale)
        } else if now >= end {
            Err(Timeout)
        } else {
            Ok(())
        }
    }
    fn compare(&self, keys: &[Candidate], end: Instant) -> Result<Option<Candidate>, SshProblem> {
        let ep = self.ep()?.clone();
        let keys = keys.to_vec();
        bounded(
            &self.cancel,
            end.min(Instant::now() + Duration::from_secs(5)),
            move || compare_host_key(&ep, &keys),
        )
    }
    fn pin_matches(&self, end: Instant) -> Result<(), SshProblem> {
        let key = self.selected.as_ref().ok_or(Stale)?;
        self.compare(std::slice::from_ref(key), end)?
            .ok_or(SshProblem::Changed)?;
        Ok(())
    }
}
struct Entry {
    window: String,
    cancel: Arc<AtomicBool>,
    pending: Mutex<Option<PendingSshCheck>>,
}
type Entries = Arc<Mutex<HashMap<String, Arc<Entry>>>>;
pub(crate) struct SshChecks {
    runner: Arc<dyn SshRunner>,
    entries: Entries,
    saving: Mutex<()>,
}
impl Default for SshChecks {
    fn default() -> Self {
        Self::new(Arc::new(Native))
    }
}
impl SshChecks {
    fn new(runner: Arc<dyn SshRunner>) -> Self {
        Self {
            runner,
            entries: Default::default(),
            saving: Mutex::new(()),
        }
    }
    fn register(&self, window: &str, id: &str) -> Arc<Entry> {
        let entry = Arc::new(Entry {
            window: window.into(),
            cancel: Arc::new(AtomicBool::new(false)),
            pending: Mutex::new(None),
        });
        self.entries
            .lock()
            .unwrap()
            .insert(id.into(), entry.clone());
        entry
    }
    fn get(&self, window: &str, id: &str) -> Option<Arc<Entry>> {
        self.entries
            .lock()
            .unwrap()
            .get(id)
            .filter(|v| v.window == window)
            .cloned()
    }
}
fn failed(id: Option<String>, step: SshStep, problem: SshProblem) -> SshCheck {
    SshCheck::Failed { id, step, problem }
}
impl crate::Core {
    pub fn ssh_check_start(&self, window: &str, draft: SshDraft) -> SshCheck {
        let id = uuid::Uuid::new_v4().to_string();
        let entry = self.ssh_checks.register(window, &id);
        let mut guard = entry.pending.lock().unwrap();
        let runner = &self.ssh_checks.runner;
        let now = runner.now();
        let mut p = PendingSshCheck {
            id: id.clone(),
            host: Host {
                id: String::new(),
                kind: HostKind::Ssh,
                name: String::new(),
                distro: None,
                enabled: true,
                target: None,
                work_root: None,
                ssh_endpoint: None,
                ssh_checked: Some(true),
                ssh_config_route: false,
            },
            key: None,
            trust: self.data_dir.join("ssh/known_hosts"),
            cancel: entry.cancel.clone(),
            stage: Stage::Next(SshStep::Port),
            selected: None,
            facts: None,
            touched: now,
        };
        let result = self.prepare(&mut p, draft, now + BUDGET).and_then(|r| {
            p.active(runner.now(), now + BUDGET)?;
            Ok(r)
        });
        match result {
            Ok(r @ (SshCheck::Next { .. } | SshCheck::ConfiguredRoute { .. })) => {
                p.touched = runner.now();
                *guard = Some(p);
                self.expire_check(id, entry.clone());
                r
            }
            other => {
                self.ssh_checks.entries.lock().unwrap().remove(&id);
                other.unwrap_or_else(|e| failed(None, SshStep::Port, e))
            }
        }
    }
    fn expire_check(&self, id: String, entry: Arc<Entry>) {
        let entries = Arc::downgrade(&self.ssh_checks.entries);
        let entry = Arc::downgrade(&entry);
        let agent = Arc::downgrade(&self.hosts.identities);
        if let Some(rt) = &self.rt {
            rt.spawn(async move {
                let mut delay = IDLE;
                loop {
                    tokio::time::sleep(delay).await;
                    let (Some(entry), Some(entries)) = (entry.upgrade(), entries.upgrade()) else {
                        return;
                    };
                    let Ok(mut guard) = entry.pending.try_lock() else {
                        delay = Duration::from_secs(1);
                        continue;
                    };
                    let Some(p) = guard.as_ref() else { return };
                    delay = IDLE.saturating_sub(p.touched.elapsed());
                    if delay.is_zero() {
                        entry.cancel.store(true, Ordering::Release);
                        entries.lock().unwrap().remove(&id);
                        guard.take();
                        if let Some(agent) = agent.upgrade() {
                            tokio::task::spawn_blocking(move || agent.end(&id));
                        }
                        return;
                    }
                }
            });
        }
    }
    fn prepare(
        &self,
        p: &mut PendingSshCheck,
        draft: SshDraft,
        end: Instant,
    ) -> Result<SshCheck, SshProblem> {
        let hosts = self.hosts.list().map_err(|_| SaveFailed)?;
        match draft {
            SshDraft::Direct {
                address,
                port,
                user,
                key_path,
                name,
            } => {
                let (address, port, user) =
                    normalize_endpoint(&address, port, &user).map_err(|_| Invalid)?;
                p.host.id = format!("ssh:direct:{}", uuid::Uuid::new_v4());
                p.host.name = name;
                p.host.ssh_endpoint = Some(SshEndpoint {
                    address,
                    port,
                    user,
                    key_path: Some(key_path.into()),
                    known_hosts: p.trust.clone(),
                });
            }
            SshDraft::Alias { alias } => {
                super::exec::plain_name(Some(&alias)).map_err(|_| Invalid)?;
                p.host.id = format!("ssh:{alias}");
                p.host.name = alias.clone();
                p.host.target = Some(alias.clone());
                if let Some(host) = hosts.iter().find(|h| h.id == p.host.id) {
                    return Ok(SshCheck::Existing { host: host.clone() });
                }
                match self.ssh_checks.runner.resolve_alias(p, end)? {
                    AliasRoute::Simple(mut ep) => {
                        ep.known_hosts = p.trust.clone();
                        p.host.ssh_endpoint = Some(ep)
                    }
                    AliasRoute::Configured => {
                        if hosts
                            .iter()
                            .any(|h| super::endpoint::same_name(&h.name, &alias))
                        {
                            return Err(SshProblem::NameTaken);
                        }
                        p.stage = Stage::Configured;
                        return Ok(SshCheck::ConfiguredRoute {
                            id: p.id.clone(),
                            alias,
                        });
                    }
                }
            }
        }
        if let Some(host) = self.hosts.find_endpoint(p.ep()?).map_err(|_| SaveFailed)? {
            return Ok(SshCheck::Existing { host });
        }
        if p.host.name.chars().any(char::is_control) {
            return Err(Invalid);
        }
        p.host.name = p.host.name.trim().into();
        if !(1..=80).contains(&p.host.name.chars().count()) {
            return Err(Invalid);
        }
        if hosts
            .iter()
            .any(|h| super::endpoint::same_name(&h.name, &p.host.name))
        {
            return Err(SshProblem::NameTaken);
        }
        if let Some(path) = &p.ep()?.key_path {
            let _budget =
                super::gate::CommandDeadline::new(end.saturating_duration_since(Instant::now()));
            let mut key = self.ssh_checks.runner.check_file(path)?;
            key.cancelled = p.cancel.clone();
            p.key = Some(key);
        }
        super::endpoint::validate(&p.host).map_err(|_| Invalid)?;
        Ok(p.next(SshStep::Port))
    }

    pub fn ssh_check_step(
        &self,
        window: &str,
        id: &str,
        action: SshAction,
        remember: bool,
    ) -> SshCheck {
        let stale = || failed(Some(id.into()), SshStep::Port, Stale);
        let Some(entry) = self.ssh_checks.get(window, id) else {
            return stale();
        };
        let Ok(mut guard) = entry.pending.try_lock() else {
            return stale();
        };
        let Some(p) = guard.as_mut() else {
            return stale();
        };
        let runner = &self.ssh_checks.runner;
        let now = runner.now();
        let mut end = now + BUDGET;
        let step = p.stage.step();
        let result = if now.saturating_duration_since(p.touched) >= IDLE
            || remember && action != SshAction::LoadKey
        {
            Err(Stale)
        } else {
            p.active(now, end)
                .and_then(|_| self.advance(p, action, remember, &mut end))
                .and_then(|r| {
                    if !matches!(r, SshCheck::Saved { .. } | SshCheck::Existing { .. }) {
                        p.active(runner.now(), end)?;
                    }
                    Ok(r)
                })
        };
        if let Some(r) = result
            .as_ref()
            .ok()
            .filter(|r| !matches!(r, SshCheck::Saved { .. } | SshCheck::Existing { .. }))
        {
            p.touched = runner.now();
            return r.clone();
        }
        self.ssh_checks.entries.lock().unwrap().remove(id);
        guard.take();
        if let Err(e) = self.hosts.identities.release(id) {
            return failed(Some(id.into()), step, e);
        }
        result.unwrap_or_else(|e| failed(Some(id.into()), step, e))
    }
    fn advance(
        &self,
        p: &mut PendingSshCheck,
        action: SshAction,
        remember: bool,
        end: &mut Instant,
    ) -> Result<SshCheck, SshProblem> {
        use SshAction::*;
        use SshStep::*;
        let runner = &self.ssh_checks.runner;
        let id = p.id.clone();
        match (p.stage, action) {
            (Stage::Next(Port), Advance) => {
                runner.reach_port(p, *end)?;
                Ok(p.next(Fingerprint))
            }
            (Stage::Next(Fingerprint), Advance) => {
                let mut keys = runner.scan_key(p, *end)?;
                p.active(runner.now(), *end)?;
                let ep = p.ep()?;
                if let Some(pin) = p.compare(&keys, *end)? {
                    p.selected = Some(pin);
                    return Ok(p.next(Login));
                }
                keys.sort_by_key(|k| ssh_trust::rank(&k.algorithm));
                let key = keys.into_iter().next().ok_or(TrustFailed)?;
                let result = SshCheck::Trust {
                    id,
                    address: ep.address.clone(),
                    port: ep.port,
                    algorithm: key.algorithm.clone(),
                    fingerprint: key.fingerprint.clone(),
                };
                p.selected = Some(key);
                p.stage = Stage::Trust;
                Ok(result)
            }
            (Stage::Trust, Confirm) => {
                let ep = p.ep()?.clone();
                let key = p.selected.clone().ok_or(Stale)?;
                let cancel = p.cancel.clone();
                let deadline = (*end).min(Instant::now() + Duration::from_secs(5));
                if let Err(e) = bounded(&p.cancel, deadline, move || {
                    pin_host_key(&ep, &key, &cancel)
                }) {
                    p.cancel.store(true, Ordering::Release);
                    return Err(e);
                }
                Ok(p.next(Login))
            }
            (Stage::Next(Login), Advance) | (Stage::NeedsAgent, LoadKey) => {
                self.revalidate_ssh(p, *end)?;
                if let Some(key) = &p.key {
                    let _budget = (action != LoadKey).then(|| {
                        super::gate::CommandDeadline::new(
                            end.saturating_duration_since(Instant::now()),
                        )
                    });
                    let agent = &self.hosts.identities;
                    if action == LoadKey {
                        agent.acquire(&id, key, remember)?;
                        *end = runner.now() + BUDGET;
                    } else if agent.loaded(key)? {
                        agent.acquire_loaded(&id, key)?;
                    } else {
                        p.stage = Stage::NeedsAgent;
                        return Ok(SshCheck::NeedsAgent { id });
                    }
                }
                p.active(runner.now(), *end)?;
                let keys = runner.scan_key(p, *end)?;
                if p.compare(&keys, *end)? != p.selected {
                    return Err(SshProblem::Changed);
                }
                p.active(runner.now(), *end)?;
                runner.login(p, *end)?;
                Ok(p.next(System))
            }
            (Stage::Next(System), Advance) => {
                self.revalidate_ssh(p, *end)?;
                p.facts = Some(runner.read_system(p, *end)?);
                Ok(p.next(Tools))
            }
            (Stage::Next(Tools), Advance) => {
                self.revalidate_ssh(p, *end)?;
                let [tmux, claude, codex] = runner.find_tools(p, *end)?;
                let mut facts = p.facts.take().ok_or(Stale)?;
                facts.tmux = tmux;
                facts.claude = claude;
                facts.codex = codex;
                p.stage = Stage::Ready;
                Ok(SshCheck::Ready { id, facts })
            }
            (Stage::Ready, Save) => {
                self.revalidate_ssh(p, *end)?;
                p.active(runner.now(), *end)?;
                // Direct IDs are unique per draft. Move their lease before persistence
                // so a failed transfer cannot leave a new host behind.
                let agent = &self.hosts.identities;
                let direct = p.key.is_some();
                if direct {
                    agent.transfer(&id, &p.host.id)?;
                }
                let result = (|| {
                    // Two alias drafts can share both ID and endpoint.
                    let _saving = self.ssh_checks.saving.lock().unwrap();
                    p.active(runner.now(), *end)?;
                    if !direct {
                        if let Some(host) =
                            self.hosts.find_endpoint(p.ep()?).map_err(|_| SaveFailed)?
                        {
                            return Ok(SshCheck::Existing { host });
                        }
                    }
                    let host = self.hosts.insert_checked(&p.host).map_err(save_error)?;
                    if host.id != p.host.id {
                        return Ok(SshCheck::Existing { host });
                    }
                    Ok(SshCheck::Saved { host })
                })();
                if direct && !matches!(result, Ok(SshCheck::Saved { .. })) {
                    agent.release(&p.host.id)?;
                }
                result
            }
            (Stage::Configured, SaveRoute) => {
                if !matches!(runner.resolve_alias(p, *end), Ok(AliasRoute::Configured)) {
                    return Err(Stale);
                }
                p.active(runner.now(), *end)?;
                let alias = p.host.target.as_deref().ok_or(Stale)?;
                match self.hosts.insert_configured_alias(alias) {
                    Ok(host) => Ok(SshCheck::Saved { host }),
                    Err(e) if e.code() == crate::error::ErrorCode::HostAlreadyExists => self
                        .hosts
                        .get(&p.host.id)
                        .map(|host| SshCheck::Existing { host })
                        .map_err(|_| SshProblem::NameTaken),
                    Err(_) => Err(SaveFailed),
                }
            }
            _ => Err(Stale),
        }
    }
    fn revalidate_ssh(&self, p: &PendingSshCheck, end: Instant) -> Result<(), SshProblem> {
        if let Some(key) = &p.key {
            key.revalidate()?
        }
        if p.host.target.is_some() {
            let AliasRoute::Simple(mut ep) = self.ssh_checks.runner.resolve_alias(p, end)? else {
                return Err(Stale);
            };
            ep.known_hosts = p.trust.clone();
            if &ep != p.ep()? {
                return Err(Stale);
            }
        }
        p.pin_matches(end)?;
        p.active(self.ssh_checks.runner.now(), end)
    }
    pub fn ssh_check_cancel(&self, window: &str, id: &str) {
        if let Some(entry) = self.ssh_checks.get(window, id) {
            entry.cancel.store(true, Ordering::Release);
            self.ssh_checks.entries.lock().unwrap().remove(id);
            if let Some(p) = entry
                .pending
                .try_lock()
                .ok()
                .and_then(|mut guard| guard.take())
            {
                self.ssh_checks
                    .runner
                    .cancel(&p, self.ssh_checks.runner.now() + BUDGET);
                self.hosts.identities.end(id)
            }
        }
    }
    pub fn ssh_cancel_window(&self, window: &str) {
        self.cancel_checks(Some(window))
    }
    pub(crate) fn cancel_checks(&self, window: Option<&str>) {
        let ids: Vec<_> = self
            .ssh_checks
            .entries
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, e)| window.is_none_or(|w| w == e.window))
            .map(|(k, e)| (e.window.clone(), k.clone()))
            .collect();
        for (owner, id) in ids {
            self.ssh_check_cancel(&owner, &id)
        }
    }
    pub fn ssh_host_load_key(
        &self,
        window: &str,
        host_id: &str,
        remember: bool,
    ) -> Option<SshProblem> {
        let id = uuid::Uuid::new_v4().to_string();
        let entry = self.ssh_checks.register(window, &id);
        let result = (|| {
            let host = self.hosts.get(host_id).map_err(|_| Stale)?;
            super::endpoint::validate(&host).map_err(|_| Invalid)?;
            let path = host
                .ssh_endpoint
                .as_ref()
                .and_then(|ep| ep.key_path.as_ref())
                .ok_or(Invalid)?;
            let mut key = self.ssh_checks.runner.check_file(path)?;
            key.cancelled = entry.cancel.clone();
            self.hosts.identities.acquire(&id, &key, remember)?;
            key.revalidate()?;
            if self.hosts.get(host_id).map_err(|_| Stale)?.ssh_endpoint != host.ssh_endpoint {
                return Err(Stale);
            }
            self.hosts.identities.transfer(&id, host_id)
        })();
        self.ssh_checks.entries.lock().unwrap().remove(&id);
        self.hosts.identities.release(&id).and(result).err()
    }
}
fn save_error(e: crate::CoreError) -> SshProblem {
    if e.code() == crate::error::ErrorCode::HostAlreadyExists {
        SshProblem::NameTaken
    } else {
        SaveFailed
    }
}

struct Native;
fn bounded_output(bytes: Vec<u8>) -> Result<String, SshProblem> {
    if bytes.len() > 65536 || bytes.contains(&0) {
        return Err(ProbeFailed);
    }
    String::from_utf8(bytes).map_err(|_| ProbeFailed)
}
fn system_facts(text: &str) -> Result<SshFacts, SshProblem> {
    let mut fields = text.lines();
    let os = fields
        .next()
        .filter(|s| !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
        .ok_or(ProbeFailed)?;
    let mut number = || {
        fields
            .next()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or(ProbeFailed)
    };
    let cpu = number()?;
    let ram_mib = number()?;
    let disk_free_mib = fields
        .next()
        .filter(|s| !s.starts_with('+'))
        .and_then(|s| s.parse::<i64>().ok())
        .and_then(|n| u32::try_from(n.max(0)).ok())
        .ok_or(ProbeFailed)?;
    if fields.next().is_some() || cpu == 0 || ram_mib == 0 {
        return Err(ProbeFailed);
    }
    Ok(SshFacts {
        os: os.into(),
        cpu,
        ram_mib,
        disk_free_mib,
        tmux: false,
        claude: false,
        codex: false,
    })
}
fn classify_alias(alias: &str) -> Result<AliasRoute, SshProblem> {
    let path = super::ssh_config_path(&super::home_dir().ok_or(AliasUnresolved)?);
    let _parent = super::sshkey::open_checked(path.parent().ok_or(AliasUnresolved)?, true)
        .map_err(|_| AliasUnresolved)?;
    let file = super::sshkey::open_checked(&path, false).map_err(|_| AliasUnresolved)?;
    let mut text = String::new();
    file.take(65537)
        .read_to_string(&mut text)
        .map_err(|_| AliasUnresolved)?;
    parse_alias(alias, &text)
}
fn parse_alias(alias: &str, text: &str) -> Result<AliasRoute, SshProblem> {
    if text.len() > 65536
        || text.contains('\0')
        || !super::parse_ssh_config(text).iter().any(|a| a == alias)
    {
        return Err(AliasUnresolved);
    }
    let mut active = true;
    let mut configured = false;
    let mut unsupported = false;
    let mut options = HashMap::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let (keyword, rest) = line.split_at(line.find([' ', '\t', '=']).ok_or(AliasUnresolved)?);
        let rest = rest.trim_start();
        let value = rest.strip_prefix('=').unwrap_or(rest).trim();
        if value.is_empty() {
            return Err(AliasUnresolved);
        }
        let name = keyword.to_ascii_lowercase();
        match name.as_str() {
            "host" => {
                active = false;
                for pattern in value.split_ascii_whitespace() {
                    if pattern == "*" || pattern.eq_ignore_ascii_case(alias) {
                        active = true
                    } else if !super::valid_target(pattern) {
                        return Err(AliasUnresolved);
                    }
                }
            }
            "match" => {
                configured = true;
                active = false;
            }
            _ if !active => continue,
            "proxyjump" | "proxycommand" | "hostkeyalias" => configured = true,
            "hostname" | "user" | "port" => {
                if options.insert(name, value).is_some_and(|old| old != value) {
                    unsupported = true
                }
            }
            "identityfile"
            | "identitiesonly"
            | "serveraliveinterval"
            | "serveralivecountmax"
            | "connecttimeout"
            | "compression"
            | "forwardagent"
            | "addkeystoagent"
            | "loglevel"
            | "addressfamily" => {}
            _ => unsupported = true,
        }
    }
    if configured {
        return Ok(AliasRoute::Configured);
    }
    if unsupported {
        return Err(AliasUnresolved);
    }
    let address = options.get("hostname").copied().unwrap_or(alias);
    let port = options
        .get("port")
        .map_or(Ok(22), |v| v.parse::<u16>())
        .map_err(|_| AliasUnresolved)?;
    let user = options.get("user").ok_or(AliasUnresolved)?;
    let (address, port, user) =
        normalize_endpoint(address, port, user).map_err(|_| AliasUnresolved)?;
    Ok(AliasRoute::Simple(SshEndpoint {
        address,
        port,
        user,
        key_path: None,
        known_hosts: PathBuf::new(),
    }))
}
fn bounded<T: Send + 'static>(
    cancel: &AtomicBool,
    end: Instant,
    work: impl FnOnce() -> Result<T, SshProblem> + Send + 'static,
) -> Result<T, SshProblem> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .spawn(move || {
            let _ = tx.send(work());
        })
        .map_err(|_| SshProblem::Unavailable)?;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(Stale);
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Timeout);
        }
        match rx.recv_timeout(left.min(Duration::from_millis(30))) {
            Ok(value) => return value,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(SshProblem::Unavailable)
            }
            Err(_) => continue,
        }
    }
}
fn drain(pipe: impl Read) -> Result<String, SshProblem> {
    let mut bytes = Vec::new();
    pipe.take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| ProbeFailed)?;
    bounded_output(bytes)
}
fn capture(
    p: &PendingSshCheck,
    end: Instant,
    cmd: std::process::Command,
    input: Option<String>,
    failure: SshProblem,
) -> Result<String, SshProblem> {
    let (success, out, err) = capture_output(p, end, cmd, input, failure)?;
    if !success {
        let err = err.to_ascii_lowercase();
        if err.contains("remote host identification has changed")
            || err.contains("host key verification failed")
        {
            return Err(SshProblem::Changed);
        }
        if err.contains("unprotected private key file") || err.contains("bad permissions") {
            return Err(SshProblem::Permissions);
        }
        return Err(failure);
    }
    Ok(out)
}
fn capture_output(
    p: &PendingSshCheck,
    end: Instant,
    mut cmd: std::process::Command,
    input: Option<String>,
    failure: SshProblem,
) -> Result<(bool, String, String), SshProblem> {
    use std::process::Stdio;
    p.active(Instant::now(), end)?;
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| SshProblem::Unavailable)?;
    let mut job = crate::proc::JobGuard::new(&child);
    #[cfg(windows)]
    if !job.is_assigned() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(SshProblem::Unavailable);
    }
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    let stdin = child.stdin.take();
    let overflow = Arc::new(AtomicBool::new(false));
    let reader = |pipe: Box<dyn Read + Send>| {
        let overflow = overflow.clone();
        std::thread::spawn(move || {
            let result = drain(pipe);
            if result.is_err() {
                overflow.store(true, Ordering::Release)
            }
            result
        })
    };
    let stdout = reader(Box::new(out));
    let stderr = reader(Box::new(err));
    let writer = std::thread::spawn(move || match (stdin, input) {
        (Some(mut stream), Some(data)) => {
            stream.write_all(data.as_bytes()).map_err(|_| TrustFailed)
        }
        _ => Ok(()),
    });
    let status = loop {
        if let Err(e) = p.active(Instant::now(), end) {
            break Err(e);
        }
        if overflow.load(Ordering::Acquire) {
            break Err(ProbeFailed);
        }
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Err(_) => break Err(failure),
            Ok(None) => std::thread::sleep(Duration::from_millis(15)),
        }
    };
    job.close();
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let status = status?;
    let out = stdout.join().map_err(|_| ProbeFailed)??;
    let err = stderr.join().map_err(|_| ProbeFailed)??;
    writer.join().map_err(|_| TrustFailed)??;
    p.active(Instant::now(), end)?;
    Ok((status.success(), out, err))
}
fn remote(
    p: &PendingSshCheck,
    end: Instant,
    script: &str,
    failure: SshProblem,
) -> Result<String, SshProblem> {
    use super::gate::{CommandDeadline, HostGate, Priority};
    let _budget = CommandDeadline::new(end.saturating_duration_since(Instant::now()));
    HostGate::global()
        .run_with(&p.host.id, Priority::User, None, || {
            let (_, args) = super::exec::host_argv(&p.host, None, "sh", &["-c", script])
                .map_err(|_| TrustFailed)?;
            let mut cmd = tool("ssh.exe")?;
            cmd.args(args);
            capture(p, end, cmd, None, failure)
        })
        .ok_or(Timeout)?
}

fn scan_records(ep: &SshEndpoint, text: &str) -> Result<Vec<Candidate>, SshProblem> {
    let mut keys: Vec<Candidate> = Vec::new();
    for row in text.lines() {
        let fields: Vec<_> = row.split_ascii_whitespace().collect();
        let [name, algorithm, blob] = fields.as_slice() else {
            return Err(TrustFailed);
        };
        if *name != ssh_trust::token(ep) || !ssh_trust::valid_blob(algorithm, blob) {
            return Err(TrustFailed);
        }
        if let Some(other) = keys.iter().find(|k| k.algorithm == *algorithm) {
            if other.blob != *blob {
                return Err(TrustFailed);
            }
            continue;
        }
        keys.push(Candidate {
            algorithm: (*algorithm).into(),
            blob: (*blob).into(),
            fingerprint: String::new(),
        });
    }
    if keys.is_empty() {
        return Err(TrustFailed);
    }
    Ok(keys)
}
fn scan_key_with(
    p: &PendingSshCheck,
    end: Instant,
    mut run: impl FnMut(&str, &[&str], Option<String>) -> Result<(bool, String), SshProblem>,
) -> Result<Vec<Candidate>, SshProblem> {
    let ep = p.ep()?;
    let (success, text) = run(
        "ssh-keyscan.exe",
        &[
            "-T",
            "4",
            "-p",
            &ep.port.to_string(),
            "-t",
            "ed25519,ecdsa,rsa",
            &ep.address,
        ],
        None,
    )?;
    let scanned = if text.trim().is_empty() {
        Vec::new()
    } else {
        scan_records(ep, &text)?
    };
    let mut keys = if success && !scanned.is_empty() {
        scanned
    } else {
        p.active(Instant::now(), end)?;
        let path = std::env::temp_dir().join(format!("termplex-hostkey-{}", uuid::Uuid::new_v4()));
        let ssh_path = super::endpoint::ssh_path(&path).map_err(|_| TrustFailed)?;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        drop(options.open(&path).map_err(|_| TrustFailed)?);
        let result = (|| {
            let user = if ep.user == "termplex-hostkey-check" {
                "termplex-hostkey-probe"
            } else {
                "termplex-hostkey-check"
            };
            let seconds = end
                .saturating_duration_since(Instant::now())
                .as_secs()
                .max(1);
            // Authentication failure is expected; the key is written during the handshake.
            run(
                "ssh.exe",
                &[
                    "-F",
                    "none",
                    "-N",
                    "-T",
                    "-o",
                    "BatchMode=yes",
                    "-o",
                    "StrictHostKeyChecking=accept-new",
                    "-o",
                    &format!("UserKnownHostsFile=\"{ssh_path}\""),
                    "-o",
                    if cfg!(windows) {
                        "GlobalKnownHostsFile=NUL"
                    } else {
                        "GlobalKnownHostsFile=/dev/null"
                    },
                    "-o",
                    "HashKnownHosts=no",
                    "-o",
                    "CheckHostIP=no",
                    "-o",
                    "UpdateHostKeys=no",
                    "-o",
                    "PreferredAuthentications=none",
                    "-o",
                    "IdentityAgent=none",
                    "-o",
                    "IdentityFile=none",
                    "-o",
                    &format!("ConnectTimeout={seconds}"),
                    "-o",
                    "LogLevel=ERROR",
                    "-p",
                    &ep.port.to_string(),
                    "-l",
                    user,
                    "--",
                    &ep.address,
                ],
                None,
            )?;
            p.active(Instant::now(), end)?;
            let text = drain(std::fs::File::open(&path).map_err(|_| TrustFailed)?)
                .map_err(|_| TrustFailed)?;
            scan_records(ep, &text)
        })();
        std::fs::remove_file(&path).map_err(|_| TrustFailed)?;
        let fallback = result?;
        if !scanned.is_empty()
            && (scanned.len() != fallback.len()
                || !fallback.iter().all(|key| scanned.contains(key)))
        {
            return Err(TrustFailed);
        }
        fallback
    };
    for key in &mut keys {
        let public = format!("{} {}\n", key.algorithm, key.blob);
        let (success, out) = run(
            "ssh-keygen.exe",
            &["-l", "-E", "sha256", "-f", "-"],
            Some(public),
        )?;
        if !success {
            return Err(TrustFailed);
        }
        let digest = out
            .split_ascii_whitespace()
            .nth(1)
            .and_then(|s| s.strip_prefix("SHA256:"))
            .ok_or(TrustFailed)?;
        if out.lines().count() != 1
            || digest.len() != 43
            || !digest
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/'))
        {
            return Err(TrustFailed);
        }
        key.fingerprint = format!("SHA256:{digest}");
    }
    Ok(keys)
}
impl SshRunner for Native {
    fn check_file(&self, path: &std::path::Path) -> Result<CheckedKey, SshProblem> {
        check_key_file(path)
    }
    fn resolve_alias(&self, p: &PendingSshCheck, end: Instant) -> Result<AliasRoute, SshProblem> {
        let alias = p.host.target.clone().ok_or(AliasUnresolved)?;
        bounded(
            &p.cancel,
            end.min(Instant::now() + Duration::from_secs(5)),
            move || classify_alias(&alias),
        )
    }
    fn reach_port(&self, p: &PendingSshCheck, end: Instant) -> Result<(), SshProblem> {
        use std::net::{TcpStream, ToSocketAddrs};
        let ep = p.ep()?.clone();
        let cancel = p.cancel.clone();
        bounded(&p.cancel, end, move || {
            let addresses = (ep.address.as_str(), ep.port)
                .to_socket_addrs()
                .map_err(|_| SshProblem::Unreachable)?;
            for addr in addresses {
                if cancel.load(Ordering::Acquire) {
                    return Err(Stale);
                }
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(Timeout);
                }
                if TcpStream::connect_timeout(&addr, left).is_ok() {
                    return Ok(());
                }
            }
            Err(SshProblem::Unreachable)
        })
    }
    fn scan_key(&self, p: &PendingSshCheck, end: Instant) -> Result<Vec<Candidate>, SshProblem> {
        let end = end.min(Instant::now() + Duration::from_secs(5));
        scan_key_with(p, end, |exe, args, input| {
            let mut cmd = tool(exe)?;
            cmd.args(args);
            capture_output(p, end, cmd, input, TrustFailed).map(|(success, out, _)| (success, out))
        })
    }
    fn login(&self, p: &PendingSshCheck, end: Instant) -> Result<(), SshProblem> {
        if !remote(p, end, "true", SshProblem::Login)?.is_empty() {
            return Err(SshProblem::Login);
        }
        Ok(())
    }
    fn read_system(&self, p: &PendingSshCheck, end: Instant) -> Result<SshFacts, SshProblem> {
        system_facts(&remote(
            p,
            end,
            r#"set -e
export LC_ALL=C
uname -s
getconf _NPROCESSORS_ONLN
awk '$1=="MemTotal:" && $3=="kB" {print int($2/1024)}' /proc/meminfo
df -Pm "$HOME" | awk 'NR==2 {print $4}'"#,
            ProbeFailed,
        )?)
    }
    fn find_tools(&self, p: &PendingSshCheck, end: Instant) -> Result<[bool; 3], SshProblem> {
        let text = remote(
            p,
            end,
            r#"for name in tmux claude codex; do if command -v "$name" >/dev/null 2>&1; then echo 1; else echo 0; fi; done"#,
            ProbeFailed,
        )?;
        let mut lines = text.lines();
        let mut flag = || match lines.next() {
            Some("1") => Ok(true),
            Some("0") => Ok(false),
            _ => Err(ProbeFailed),
        };
        let result = [flag()?, flag()?, flag()?];
        if lines.next().is_some() {
            return Err(ProbeFailed);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{SshAction::*, SshCheck::*, SshDraft, SshProblem::*, SshStep};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    #[derive(Default)]
    struct FakeSshRunner {
        logins: AtomicUsize,
        changed: AtomicBool,
        clock: AtomicUsize,
        origin: std::sync::OnceLock<Instant>,
        route: AtomicBool,
        port_delay: AtomicUsize,
        abort_at: Mutex<Option<SshStep>>,
    }
    impl SshRunner for FakeSshRunner {
        fn check_file(&self, path: &std::path::Path) -> Result<CheckedKey, SshProblem> {
            super::super::ssh_identity::open_key(path)
        }
        fn now(&self) -> Instant {
            *self.origin.get_or_init(Instant::now)
                + Duration::from_secs(self.clock.load(SeqCst) as u64)
        }
        fn resolve_alias(&self, p: &PendingSshCheck, _: Instant) -> Result<AliasRoute, SshProblem> {
            if self.route.load(SeqCst) {
                return Ok(AliasRoute::Configured);
            }
            Ok(AliasRoute::Simple(SshEndpoint {
                address: "box.test".into(),
                port: 22,
                user: "dev".into(),
                key_path: None,
                known_hosts: p.trust.clone(),
            }))
        }
        fn reach_port(&self, p: &PendingSshCheck, _: Instant) -> Result<(), SshProblem> {
            if *self.abort_at.lock().unwrap() == Some(SshStep::Port) {
                self.cancel(p, self.now())
            }
            self.clock.fetch_add(self.port_delay.load(SeqCst), SeqCst);
            Ok(())
        }
        fn scan_key(&self, p: &PendingSshCheck, _: Instant) -> Result<Vec<Candidate>, SshProblem> {
            if *self.abort_at.lock().unwrap() == Some(SshStep::Fingerprint) {
                self.cancel(p, self.now())
            }
            Ok(vec![Candidate {
                algorithm: "ssh-ed25519".into(),
                blob: if self.changed.load(SeqCst) {
                    "AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"
                } else {
                    "AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
                }
                .into(),
                fingerprint: "SHA256:fixture".into(),
            }])
        }
        fn login(&self, p: &PendingSshCheck, _: Instant) -> Result<(), SshProblem> {
            if *self.abort_at.lock().unwrap() == Some(SshStep::Login) {
                self.cancel(p, self.now())
            }
            self.logins.fetch_add(1, SeqCst);
            Ok(())
        }
        fn read_system(&self, p: &PendingSshCheck, _: Instant) -> Result<SshFacts, SshProblem> {
            if *self.abort_at.lock().unwrap() == Some(SshStep::System) {
                self.cancel(p, self.now())
            }
            system_facts("Linux\n4\n8192\n1024\n")
        }
        fn find_tools(&self, p: &PendingSshCheck, _: Instant) -> Result<[bool; 3], SshProblem> {
            if *self.abort_at.lock().unwrap() == Some(SshStep::Tools) {
                self.cancel(p, self.now())
            }
            Ok([true, false, true])
        }
        fn cancel(&self, p: &PendingSshCheck, _: Instant) {
            p.cancel.store(true, SeqCst)
        }
    }
    fn setup() -> (crate::testing::TestDir, crate::Core, Arc<FakeSshRunner>) {
        let dir = crate::testing::temp_dir();
        let mut core =
            crate::Core::open_with_primaries(dir.path(), Arc::new(crate::events::NullSink), &[])
                .unwrap();
        let runner = Arc::new(FakeSshRunner::default());
        core.ssh_checks = SshChecks::new(runner.clone());
        (dir, core, runner)
    }
    fn start(core: &crate::Core) -> String {
        let result = core.ssh_check_start(
            "win",
            SshDraft::Alias {
                alias: "box".into(),
            },
        );
        assert!(
            matches!(
                result,
                Next {
                    step: SshStep::Port,
                    ..
                }
            ),
            "start must only schedule the port check"
        );
        let Next { id, .. } = result else {
            unreachable!()
        };
        id
    }
    #[test]
    fn explicit_trust_before_login_and_save() {
        let (_dir, core, runner) = setup();
        let id = start(&core);
        let step = |action| core.ssh_check_step("win", &id, action, false);
        assert!(matches!(
            core.ssh_check_step("other", &id, Advance, false),
            Failed { problem: Stale, .. }
        ));
        assert!(matches!(
            step(Advance),
            Next {
                step: SshStep::Fingerprint,
                ..
            }
        ));
        assert!(matches!(step(Advance), Trust { .. }));
        assert!(!core.data_dir.join("ssh/known_hosts").exists());
        assert!(matches!(step(Advance), Failed { problem: Stale, .. }));
        assert_eq!(runner.logins.load(SeqCst), 0);
        let id = start(&core);
        assert!(matches!(
            core.ssh_check_step("win", &id, Save, false),
            Failed { .. }
        ));
        assert_eq!(core.hosts.list().unwrap().len(), 1);
        let id = start(&core);
        let step = |action| core.ssh_check_step("win", &id, action, false);
        step(Advance);
        step(Advance);
        assert!(matches!(
            step(Confirm),
            Next {
                step: SshStep::Login,
                ..
            }
        ));
        runner.changed.store(true, SeqCst);
        assert!(matches!(
            step(Advance),
            Failed {
                problem: Changed,
                ..
            }
        ));
        assert_eq!(runner.logins.load(SeqCst), 0);
        assert_eq!(core.hosts.list().unwrap().len(), 1);
    }
    #[test]
    fn one_save_after_all_steps_and_expired_checks_stay_closed() {
        let (_dir, core, runner) = setup();
        let id = start(&core);
        runner.clock.store(301, SeqCst);
        assert!(matches!(
            core.ssh_check_step("win", &id, Advance, false),
            Failed { problem: Stale, .. }
        ));
        let id = start(&core);
        let step = |action| core.ssh_check_step("win", &id, action, false);
        step(Advance);
        step(Advance);
        step(Confirm);
        assert!(matches!(
            step(Advance),
            Next {
                step: SshStep::System,
                ..
            }
        ));
        assert!(matches!(
            step(Advance),
            Next {
                step: SshStep::Tools,
                ..
            }
        ));
        assert!(matches!(
            step(Advance),
            Ready {
                facts: SshFacts { claude: false, .. },
                ..
            }
        ));
        assert!(matches!(step(Save), Saved { .. }));
        assert!(matches!(step(Save), Failed { .. }));
        assert_eq!(core.hosts.list().unwrap().len(), 2);
        assert!(matches!(
            core.ssh_check_start(
                "win",
                SshDraft::Alias {
                    alias: "box".into()
                }
            ),
            Existing { .. }
        ));
    }
    #[test]
    fn configured_requires_explicit_save_and_reclassification() {
        let (_dir, core, runner) = setup();
        runner.route.store(true, SeqCst);
        let draft = || SshDraft::Alias {
            alias: "box".into(),
        };
        let ConfiguredRoute { id, .. } = core.ssh_check_start("win", draft()) else {
            panic!("configured alias should pause")
        };
        runner.route.store(false, SeqCst);
        assert!(matches!(
            core.ssh_check_step("win", &id, SaveRoute, false),
            Failed { problem: Stale, .. }
        ));
        runner.route.store(true, SeqCst);
        let ConfiguredRoute { id, .. } = core.ssh_check_start("win", draft()) else {
            unreachable!()
        };
        assert!(matches!(
            core.ssh_check_step("win", &id, SaveRoute, false),
            Saved {
                host: Host {
                    ssh_config_route: true,
                    ..
                }
            }
        ));
        assert_eq!(runner.logins.load(SeqCst), 0);
        assert!(!core.data_dir.join("ssh/known_hosts").exists());
    }
    #[test]
    fn rejects_invalid_probe_output() {
        assert!(bounded_output(vec![0; 65537]).is_err());
        assert!(bounded_output(vec![255]).is_err());
        assert!(system_facts("Linux\n-1\n2\n3").is_err());
    }
    #[test]
    fn scan_validates_wire_types_endpoints_and_conflicting_keys() {
        let ep = SshEndpoint {
            address: "box.invalid".into(),
            port: 2222,
            user: "dev".into(),
            key_path: None,
            known_hosts: PathBuf::new(),
        };
        let ed = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
        let other =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC";
        let rsa="ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABAQDIAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
        let ec="ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
        let name = "[box.invalid]:2222";
        let valid = format!("{name} {rsa}\n{name} {ec}\n{name} {ed}\n{name} {ed}");
        let mut keys = scan_records(&ep, &valid).unwrap();
        assert_eq!(keys.len(), 3);
        keys.sort_by_key(|k| ssh_trust::rank(&k.algorithm));
        assert_eq!(keys[0].algorithm, "ssh-ed25519");
        for bad in [
            format!("{valid}\n{name} {other}"),
            format!("box.invalid {ed}"),
            format!("{name} {ed} extra"),
            format!("{name} {}", ed.replace("ssh-ed25519", "ssh-rsa")),
            format!("{name} ssh-dss AAAA"),
        ] {
            assert_eq!(scan_records(&ep, &bad), Err(TrustFailed));
        }
    }
    const SCAN_RECORD: &str = "[box.test]:2222 ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB\n";
    const SCAN_FINGERPRINT: &str = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

    fn with_scan_pending<T>(test: impl FnOnce(&PendingSshCheck) -> T) -> T {
        let (_dir, core, _runner) = setup();
        let id = start(&core);
        let entry = core.ssh_checks.get("win", &id).unwrap();
        let mut guard = entry.pending.lock().unwrap();
        let pending = guard.as_mut().unwrap();
        pending.host.ssh_endpoint.as_mut().unwrap().port = 2222;
        test(pending)
    }

    fn handshake_file(args: &[&str]) -> PathBuf {
        let path = args
            .iter()
            .find_map(|arg| arg.strip_prefix("UserKnownHostsFile=\""))
            .and_then(|path| path.strip_suffix('"'))
            .expect("private known-hosts file");
        PathBuf::from(path)
    }

    #[test]
    fn scan_falls_back_to_handshake_when_keyscan_finds_nothing() {
        with_scan_pending(|p| {
            for (success, record) in [
                (false, ""),
                (true, ""),
                (false, SCAN_RECORD),
                (true, SCAN_RECORD),
            ] {
                let mut path = None;
                let keys =
                    scan_key_with(p, Instant::now() + BUDGET, |exe, args, input| match exe {
                        "ssh-keyscan.exe" => Ok((success, record.into())),
                        "ssh.exe" => {
                            assert!(!success || record.is_empty());
                            let file = handshake_file(args);
                            std::fs::write(&file, SCAN_RECORD).unwrap();
                            path = Some(file);
                            Ok((false, String::new()))
                        }
                        "ssh-keygen.exe" => {
                            assert!(SCAN_RECORD.contains(input.unwrap().trim()));
                            Ok((true, format!("256 {SCAN_FINGERPRINT} (ED25519)")))
                        }
                        _ => panic!("unexpected program"),
                    })
                    .expect("handshake obtains host key even after authentication failure");
                assert_eq!(keys.len(), 1);
                assert_eq!(keys[0].fingerprint, SCAN_FINGERPRINT);
                if !success || record.is_empty() {
                    assert!(!path.expect("handshake ran").exists());
                } else {
                    assert!(path.is_none());
                }
            }
        });
    }

    #[test]
    fn handshake_fallback_uses_private_known_hosts_and_no_auth() {
        with_scan_pending(|p| {
            let mut path = None;
            let result = scan_key_with(p, Instant::now() + BUDGET, |exe, args, _| match exe {
                "ssh-keyscan.exe" => Ok((false, String::new())),
                "ssh.exe" => {
                    for flag in [
                        "BatchMode=yes",
                        "StrictHostKeyChecking=accept-new",
                        "PreferredAuthentications=none",
                        "IdentityAgent=none",
                        "IdentityFile=none",
                        "LogLevel=ERROR",
                        "HashKnownHosts=no",
                        "UpdateHostKeys=no",
                        "-N",
                    ] {
                        assert!(args.contains(&flag));
                    }
                    assert!(args.windows(2).any(|pair| pair == ["-F", "none"]));
                    assert!(args.windows(2).any(|pair| pair == ["-p", "2222"]));
                    assert!(args
                        .windows(2)
                        .any(|pair| pair[0] == "-l" && pair[1] != p.ep().unwrap().user));
                    assert!(args.contains(&if cfg!(windows) {
                        "GlobalKnownHostsFile=NUL"
                    } else {
                        "GlobalKnownHostsFile=/dev/null"
                    }));
                    let seconds = args
                        .iter()
                        .find_map(|arg| arg.strip_prefix("ConnectTimeout="))
                        .unwrap()
                        .parse::<u64>()
                        .unwrap();
                    assert!((1..=BUDGET.as_secs()).contains(&seconds));
                    let file = handshake_file(args);
                    assert_ne!(file, p.trust);
                    assert_eq!(std::fs::read(&file).unwrap(), b"");
                    path = Some(file);
                    Ok((false, String::new()))
                }
                _ => panic!("unexpected program"),
            });
            assert_eq!(result, Err(TrustFailed));
            assert!(!path.expect("handshake ran").exists());
            assert!(!p.trust.exists());
        });
    }

    #[test]
    fn scan_fails_when_keyscan_and_handshake_disagree() {
        with_scan_pending(|p| {
            let mut called = false;
            let result = scan_key_with(p, Instant::now() + BUDGET, |exe, args, _| match exe {
                "ssh-keyscan.exe" => Ok((false, SCAN_RECORD.into())),
                "ssh.exe" => {
                    called = true;
                    let other = SCAN_RECORD.replace(
                        "IAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB",
                        "IAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC",
                    );
                    std::fs::write(handshake_file(args), other).unwrap();
                    Ok((false, String::new()))
                }
                _ => panic!("conflicting key must not be fingerprinted"),
            });
            assert!(
                called,
                "nonzero keyscan requires fallback even with partial output"
            );
            assert_eq!(result, Err(TrustFailed));
        });
    }

    #[test]
    fn handshake_temp_files_removed_on_timeout() {
        with_scan_pending(|p| {
            for error in [Timeout, Stale] {
                let mut path = None;
                let result = scan_key_with(p, Instant::now() + BUDGET, |exe, args, _| match exe {
                    "ssh-keyscan.exe" => Ok((false, String::new())),
                    "ssh.exe" => {
                        let file = handshake_file(args);
                        std::fs::write(&file, SCAN_RECORD).unwrap();
                        path = Some(file);
                        Err(error)
                    }
                    _ => panic!("unexpected program"),
                });
                assert_eq!(result, Err(error));
                assert!(!path.expect("handshake ran").exists());
            }
        });
    }
    #[test]
    fn draft_rejects_client_route_and_credential_fields() {
        for forbidden in ["passphrase", "configured_route", "fingerprint"] {
            let mut draft = serde_json::json!({"kind":"alias","alias":"box"});
            draft[forbidden] = serde_json::json!(true);
            assert!(serde_json::from_value::<SshDraft>(draft).is_err());
        }
    }

    #[test]
    fn bughunt_full_home_disk_does_not_hide_system_facts() {
        let facts = system_facts("Linux\n4\n8192\n-1\n").expect("valid df output");
        assert_eq!(facts.disk_free_mib, 0);
    }

    #[test]
    fn config_routes_are_not_inferred_from_unrelated_hosts() {
        let text="Host other\n ProxyJump jump\nHost box\n HostName Box.test\n User dev\n Port 2200\n IdentityFile key\n";
        let AliasRoute::Simple(ep) = parse_alias("box", text).unwrap() else {
            panic!("unrelated proxy")
        };
        assert_eq!(
            (ep.address.as_str(), ep.user.as_str(), ep.port),
            ("box.test", "dev", 2200)
        );
        for route in [
            "ProxyJump jump",
            "ProxyCommand example",
            "HostKeyAlias pinned",
            "Match exec example",
        ] {
            assert!(matches!(
                parse_alias("box", &format!("Host box\n {route}")),
                Ok(AliasRoute::Configured)
            ));
        }
        for config in [
            "Host unknown\nUser dev",
            "Host box\nUser dev\nPort 22\nPort 2200",
            "Host box\n User dev\n Include other",
            "Host box\nHostName target",
            "Host box\n User dev\n HostName -bad",
        ] {
            assert!(matches!(parse_alias("box", config), Err(AliasUnresolved)));
        }
        assert!(parse_alias(
            "box",
            &format!("Host box\nUser dev\n#{}", "a".repeat(65536))
        )
        .is_err());
    }
    #[test]
    fn wrong_window_cancel_is_ignored_and_close_revokes_trust() {
        let (_dir, core, runner) = setup();
        let id = start(&core);
        core.ssh_check_cancel("other", &id);
        let step = |action| core.ssh_check_step("win", &id, action, false);
        step(Advance);
        assert!(matches!(step(Advance), Trust { .. }));
        core.ssh_cancel_window("win");
        core.ssh_check_cancel("win", &id);
        assert!(matches!(step(Confirm), Failed { problem: Stale, .. }));
        assert!(!core.data_dir.join("ssh/known_hosts").exists());
        assert_eq!(runner.logins.load(SeqCst), 0);
    }
    #[test]
    fn reply_at_deadline_is_rejected_and_consumes_id() {
        let (_dir, core, runner) = setup();
        let id = start(&core);
        runner.port_delay.store(10, SeqCst);
        let step = || core.ssh_check_step("win", &id, Advance, false);
        assert!(matches!(
            step(),
            Failed {
                problem: Timeout,
                step: SshStep::Port,
                ..
            }
        ));
        assert!(matches!(step(), Failed { problem: Stale, .. }));
        assert_eq!(core.hosts.list().unwrap().len(), 1);
    }
    #[test]
    fn cancellation_discards_each_in_flight_machine_reply() {
        for step in [
            SshStep::Port,
            SshStep::Fingerprint,
            SshStep::Login,
            SshStep::System,
            SshStep::Tools,
        ] {
            let (_dir, core, runner) = setup();
            let id = start(&core);
            *runner.abort_at.lock().unwrap() = Some(step);
            let mut result = None;
            for action in [Advance, Advance, Confirm, Advance, Advance, Advance] {
                let reply = core.ssh_check_step("win", &id, action, false);
                if matches!(reply, Failed { .. }) {
                    result = Some(reply);
                    break;
                }
            }
            assert!(matches!(result,Some(Failed{problem:Stale,step:failed,..}) if failed==step));
            assert_eq!(core.hosts.list().unwrap().len(), 1);
        }
    }
    #[test]
    fn denied_trust_write_and_bad_remember_fail_closed() {
        let (_dir, core, runner) = setup();
        let id = start(&core);
        assert!(matches!(
            core.ssh_check_step("win", &id, Advance, true),
            Failed { problem: Stale, .. }
        ));
        let id = start(&core);
        let step = |action| core.ssh_check_step("win", &id, action, false);
        step(Advance);
        step(Advance);
        std::fs::write(core.data_dir.join("ssh"), "blocked").unwrap();
        assert!(matches!(
            step(Confirm),
            Failed {
                problem: TrustFailed,
                ..
            }
        ));
        assert_eq!(runner.logins.load(SeqCst), 0);
        assert_eq!(core.hosts.list().unwrap().len(), 1);
    }
    #[test]
    fn same_alias_second_save_returns_existing() {
        let (_dir, core, _) = setup();
        let first = start(&core);
        let second = start(&core);
        for id in [&first, &second] {
            let step = |action| core.ssh_check_step("win", id, action, false);
            step(Advance);
            if matches!(step(Advance), Trust { .. }) {
                step(Confirm);
            }
            step(Advance);
            step(Advance);
            assert!(matches!(step(Advance), Ready { .. }));
        }
        assert!(matches!(
            core.ssh_check_step("win", &first, Save, false),
            Saved { .. }
        ));
        assert!(matches!(
            core.ssh_check_step("win", &second, Save, false),
            Existing { .. }
        ));
        assert_eq!(core.hosts.list().unwrap().len(), 2);
    }

    #[test]
    fn direct_and_alias_race_saves_only_one_endpoint() {
        let (dir, core, _runner) = setup();
        let file = dir.path().join("fixture");
        std::fs::File::create_new(&file).unwrap();
        let direct = || SshDraft::Direct {
            address: "BOX.test.".into(),
            port: 22,
            user: "dev".into(),
            name: " Direct ".into(),
            key_path: file.to_str().unwrap().into(),
        };
        let Next { id: first, .. } = core.ssh_check_start("win", direct()) else {
            panic!("direct draft")
        };
        let second = start(&core);
        for id in [&first, &second] {
            let step = |action| core.ssh_check_step("win", id, action, false);
            step(Advance);
            if matches!(step(Advance), Trust { .. }) {
                step(Confirm);
            }
            step(Advance);
            step(Advance);
            assert!(matches!(step(Advance), Ready { .. }));
        }
        let save = |id: &str| core.ssh_check_step("win", id, Save, false);
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| save(&first));
            let b = s.spawn(|| save(&second));
            (a.join().unwrap(), b.join().unwrap())
        });
        assert!(matches!(
            (a, b),
            (Saved { .. }, Existing { .. }) | (Existing { .. }, Saved { .. })
        ));
        assert_eq!(core.hosts.list().unwrap().len(), 2);
        assert!(matches!(
            core.ssh_check_start("win", direct()),
            Existing { .. }
        ));
    }

    #[test]
    fn enrollment_reopens_two_users_with_one_pin_and_independent_transports() {
        use crate::hosts::exec::{host_argv, ssh_forward_argv};
        use crate::sessions::terminal::enrollment_requests;

        let (dir, core, runner) = setup();
        let trust = dir.path().join("ssh").join("known_hosts");
        let enroll = |user: &str, first: bool| {
            let key = dir.path().join(format!("fixture-{user}"));
            std::fs::File::create_new(&key).unwrap();
            let draft = || SshDraft::Direct {
                address: "box.test".into(),
                port: 2222,
                user: user.into(),
                name: user.into(),
                key_path: key.to_str().unwrap().into(),
            };
            let Next { id, .. } = core.ssh_check_start("win", draft()) else {
                panic!("direct draft rejected")
            };
            let step = |action| core.ssh_check_step("win", &id, action, false);
            step(Advance);
            let scan = step(Advance);
            if first {
                assert!(matches!(scan, Trust { .. }));
                step(Confirm);
            } else {
                assert!(matches!(
                    scan,
                    Next {
                        step: SshStep::Login,
                        ..
                    }
                ));
            }
            step(Advance);
            step(Advance);
            assert!(matches!(step(Advance), Ready { .. }));
            let Saved { host } = step(Save) else {
                panic!("not saved")
            };
            assert!(matches!(step(Save), Failed { problem: Stale, .. }));
            assert!(
                matches!(core.ssh_check_start("win", draft()), Existing { host: h } if h.id == host.id)
            );
            host.id
        };
        let first = enroll("first", true);
        let pin = std::fs::read(&trust).unwrap();
        let second = enroll("second", false);
        assert_eq!(std::fs::read(&trust).unwrap(), pin);
        assert_eq!(runner.logins.load(SeqCst), 2);
        assert!(core.ssh_checks.entries.lock().unwrap().is_empty());
        drop(core);
        let reopened =
            crate::Core::open_with_primaries(dir.path(), Arc::new(crate::events::NullSink), &[])
                .unwrap();
        assert_eq!(reopened.hosts.list().unwrap().len(), 3);
        let verify = |id: &str, user: &str, session: &str| {
            let mut host = reopened.hosts.get(id).unwrap();
            assert_eq!(host.id, id);
            let ep = host.ssh_endpoint.as_ref().unwrap();
            assert_eq!(ep.known_hosts, trust);
            assert_eq!(
                ep.key_path.as_ref().unwrap(),
                &dir.path().join(format!("fixture-{user}"))
            );
            host.work_root = Some("/srv/work".into());
            let mut requests = enrollment_requests(&host, session);
            requests.push(crate::monitor::remote::probe_argv(&host).unwrap().1);
            requests.push(ssh_forward_argv(&host, 8000, 80).unwrap().1);
            requests.push(
                host_argv(&host, Some("/srv/repo"), "git", &["status"])
                    .unwrap()
                    .1,
            );
            for args in requests {
                for word in [
                    "box.test",
                    "2222",
                    user,
                    "StrictHostKeyChecking=yes",
                    "HostKeyAlgorithms=ssh-ed25519",
                ] {
                    assert!(args.iter().any(|arg| arg == word));
                }
                assert!(args.windows(2).any(|pair| {
                    pair[0] == "-i"
                        && pair[1]
                            .to_string_lossy()
                            .ends_with(&format!("fixture-{user}"))
                }));
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(|| verify(&first, "first", "019a9c20-1234-7000-8000-12345678abcd"));
            scope.spawn(|| verify(&second, "second", "019a9c20-1234-7000-8000-12345678dcba"));
        });
        assert_eq!(std::fs::read(&trust).unwrap(), pin);
        assert!(reopened.ssh_checks.entries.lock().unwrap().is_empty());
        drop(reopened);
    }
}
