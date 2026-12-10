//! Windows toasts for session state changes (S-NT-1, S-NT-2). The rules live in `ac_core::notify_rules`; this file
//! keeps what the rules need to know about the app (which state each session was in, whether the window is focused,
//! which session is open) and shows the toast.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ac_core::events::{CoreEvent, EventSink};
use ac_core::model::{Language, NotifyKind, Session, SessionState, Settings};
use ac_core::notify_rules::{notification_text, should_notify, should_notify_bell, NotifyPrefs};
use tauri::AppHandle;
use windows::core::{h, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

use crate::state;

/// The product name (S-GL-3): the toast titles and the tray use it.
pub(crate) const APP_NAME: &str = "Termplex";

/// How long after a toast the next focus of the window counts as the click on it.
const CLICK_WINDOW: Duration = Duration::from_secs(60);

/// A session earns at most one bell toast in this long: a `cat` of a file full of BEL must not flood the Action Center.
const BELL_EVERY: Duration = Duration::from_secs(10);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the toast rules need to know about the app. Every method is safe to call from any thread: the core emits
/// events from its own, and Tauri reports the window focus from the main one.
pub struct Notifier {
    /// The last state seen for every session, so a change can be told from a repeat.
    prev: Mutex<HashMap<String, SessionState>>,
    focused: AtomicBool,
    shutting_down: AtomicBool,
    /// The session whose chat is on screen, as the UI reports it (`None` for the grid, the settings, nothing).
    open_session: Mutex<Option<String>>,
    /// The session of the last toast and when it was shown: the click on a toast is not reported (`show` sets no
    /// handler), so focusing the window soon after one stands in for it.
    pending_open: Mutex<Option<(String, Instant)>>,
    /// When each session last earned a bell toast.
    bells: Mutex<HashMap<String, Instant>>,
}

impl Notifier {
    pub fn new(focused: bool) -> Self {
        Self {
            prev: Mutex::new(HashMap::new()),
            focused: AtomicBool::new(focused),
            shutting_down: AtomicBool::new(false),
            open_session: Mutex::new(None),
            pending_open: Mutex::new(None),
            bells: Mutex::new(HashMap::new()),
        }
    }

    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::Release);
    }

    /// Remember where every session stands now, so the first change after the app starts is told from a repeat.
    pub fn seed(&self, sessions: &[Session]) {
        let mut prev = lock(&self.prev);
        for session in sessions {
            prev.insert(session.id.clone(), session.state);
        }
    }

    pub fn forget(&self, id: &str) {
        lock(&self.prev).remove(id);
        lock(&self.bells).remove(id);
    }

    pub fn set_open_session(&self, id: Option<String>) {
        *lock(&self.open_session) = id;
    }

    /// The window gained or lost focus. When it gained it within a minute of a toast, that toast's session is
    /// returned (once) for the UI to open.
    pub fn set_focused(&self, focused: bool, now: Instant) -> Option<String> {
        self.focused.store(focused, Ordering::SeqCst);
        if !focused {
            return None;
        }
        let (id, at) = lock(&self.pending_open).take()?;
        (now.saturating_duration_since(at) <= CLICK_WINDOW).then_some(id)
    }

    /// A session changed: remember its state and say which toast it earns, if any, with the language to word it in.
    /// `settings` is only asked for when the session entered a state that can earn one. A session never seen before
    /// counts as having been `Starting`, so a first sight of `NeedsPermission` is news.
    pub fn on_session(
        &self,
        session: &Session,
        settings: impl FnOnce() -> Option<Settings>,
        now: Instant,
    ) -> Option<(NotifyKind, Language)> {
        if self.shutting_down.load(Ordering::Acquire) {
            return None;
        }
        let prev = lock(&self.prev)
            .insert(session.id.clone(), session.state)
            .unwrap_or(SessionState::Starting);
        if prev == session.state
            || !matches!(
                session.state,
                SessionState::NeedsPermission
                    | SessionState::WaitingInput
                    | SessionState::Error
                    | SessionState::Exited
            )
        {
            return None;
        }
        let settings = settings()?;
        let prefs = NotifyPrefs {
            permission: settings.notify_permission,
            turn_done: settings.notify_turn_done,
        };
        let open = lock(&self.open_session).clone();
        let kind = should_notify(
            prev,
            session.state,
            session.unread,
            session.switch.limit.is_some(),
            self.focused.load(Ordering::SeqCst),
            open.as_deref(),
            &session.id,
            &prefs,
            &settings.notifications,
        )?;
        *lock(&self.pending_open) = Some((session.id.clone(), now));
        Some((kind, settings.language))
    }

    /// A terminal session rang its bell: the toast it earns, if any, with the language to word it in (S-NT-1,
    /// `notifications.5`). A bell changes no state, so it has its own entry point next to `on_session`. A session
    /// earns one toast in `BELL_EVERY`; that is checked first, so a flood of bells costs a lookup each and not a read
    /// of the settings.
    pub fn on_bell(
        &self,
        session: &Session,
        settings: impl FnOnce() -> Option<Settings>,
        now: Instant,
    ) -> Option<(NotifyKind, Language)> {
        if self.shutting_down.load(Ordering::Acquire) {
            return None;
        }
        let toasted = lock(&self.bells).get(&session.id).copied();
        if toasted.is_some_and(|at| now.saturating_duration_since(at) < BELL_EVERY) {
            return None;
        }
        let settings = settings()?;
        let open = lock(&self.open_session).clone();
        let kind = should_notify_bell(
            &settings.terminal,
            self.focused.load(Ordering::SeqCst),
            open.as_deref(),
            &session.id,
            &settings.notifications,
        )?;
        lock(&self.bells).insert(session.id.clone(), now);
        *lock(&self.pending_open) = Some((session.id.clone(), now));
        Some((kind, settings.language))
    }
}

/// The settings test toast: the product name and a line in the current language.
pub fn test_text(language: Language) -> (String, String) {
    let body = match language.resolved() {
        Language::Vi => "Thông báo thử nghiệm",
        Language::En | Language::System => "Test notification",
    };
    (APP_NAME.to_string(), body.to_string())
}

/// Shows a toast. Failures are returned so the test command can say why nothing appeared. Not through the notification
/// plugin: it put an activation and a dismissal handler on every toast, and Windows kept about three handles in the app
/// for each until it quit (PERF.md soak). Nothing here needs those events: a click shows as the window taking focus.
pub fn show(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    toast(title, body)
        .and_then(|toast| {
            ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(app_id(app)))?
                .Show(&toast)
        })
        .map_err(|e| e.to_string())
}

/// The id Windows files the toast under: the app's identifier, which the installer registers. A build run from
/// `target\debug` or `target\release` has none registered, so it borrows PowerShell's, as the notification plugin did.
fn app_id(app: &AppHandle) -> String {
    let built = tauri::utils::platform::current_exe().is_ok_and(|exe| {
        exe.parent()
            .is_some_and(|dir| dir.ends_with("target/debug") || dir.ends_with("target/release"))
    });
    if built {
        r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe".into()
    } else {
        app.config().identifier.clone()
    }
}

/// The title, an empty line and the body, silent and short, as the plugin built it. The texts go in as text nodes, so
/// a session title is never read as markup.
fn toast(title: &str, body: &str) -> windows::core::Result<ToastNotification> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(h!(
        r#"<toast duration="short"><visual><binding template="ToastGeneric"><text id="1"/><text id="2"/><text id="3"/></binding></visual><audio silent="true"/></toast>"#
    ))?;
    let texts = xml.GetElementsByTagName(h!("text"))?;
    texts.Item(0)?.SetInnerText(&HSTRING::from(title))?;
    texts.Item(2)?.SetInnerText(&HSTRING::from(body))?;
    ToastNotification::CreateToastNotification(&xml)
}

/// The toast an event earns, as the title and the body to show: what the rules say about a session that changed or a
/// terminal that rang its bell. `settings` is only asked for when the event can earn one.
fn toast_for(
    notifier: &Notifier,
    ev: &CoreEvent,
    settings: impl FnOnce() -> Option<Settings>,
    now: Instant,
) -> Option<(String, String)> {
    if let CoreEvent::ResourceLimit { session, rule } = ev {
        if notifier.shutting_down.load(Ordering::Acquire) {
            return None;
        }
        let settings = settings()?;
        if !settings.notifications.enabled {
            return None;
        }
        let ram = matches!(
            rule,
            ac_core::hosts::watchdog::Rule::SessionRam | ac_core::hosts::watchdog::Rule::TeamRam
        );
        let body = match (settings.language.resolved(), ram) {
            (Language::Vi, true) => "Vượt giới hạn RAM",
            (Language::Vi, false) => "Vượt giới hạn CPU",
            (_, true) => "RAM limit exceeded",
            (_, false) => "CPU limit exceeded",
        };
        *lock(&notifier.pending_open) = Some((session.id.clone(), now));
        return Some((session.title.clone(), body.into()));
    }
    let (earned, session) = match ev {
        CoreEvent::SessionChanged(session) => {
            (notifier.on_session(session, settings, now), session)
        }
        CoreEvent::TerminalBell(session) => (notifier.on_bell(session, settings, now), session),
        _ => return None,
    };
    let (kind, language) = earned?;
    Some(notification_text(kind, language, &session.title))
}

fn forward_to_window(ev: &CoreEvent) -> bool {
    !matches!(
        ev,
        CoreEvent::TerminalBell(_) | CoreEvent::ResourceLimit { .. }
    )
}

/// Wraps the core sink and earns desktop toasts; notifier-only events stay out of the window queue.
pub struct NotifyingSink {
    inner: Arc<dyn EventSink>,
    notifier: Arc<Notifier>,
    app: AppHandle,
}

impl NotifyingSink {
    pub fn new(inner: Arc<dyn EventSink>, notifier: Arc<Notifier>, app: AppHandle) -> Self {
        Self {
            inner,
            notifier,
            app,
        }
    }
}

impl EventSink for NotifyingSink {
    fn emit(&self, ev: CoreEvent) {
        // Not readable while the core is still opening (it recovers sessions then): no toast for those.
        let settings = || state::core(&self.app).ok()?.settings.get().ok();
        if let Some((title, body)) = toast_for(&self.notifier, &ev, settings, Instant::now()) {
            if let Err(error) = show(&self.app, &title, &body) {
                tracing::warn!("could not show a notification: {error}");
            }
        }
        if let CoreEvent::SessionRemoved { id } = &ev {
            self.notifier.forget(id);
        }
        if forward_to_window(&ev) {
            self.inner.emit(ev);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    use ac_core::db::Db;
    use ac_core::events::NullSink;
    use ac_core::model::{
        AgentKind, Language, NotifyKind, Session, SessionMode, SessionState, Settings,
        SettingsPatch, WorkStatus,
    };
    use ac_core::settings::SettingsService;
    use ac_core::settings_blocks::{NotificationsSettings, TerminalSettings};

    use super::*;

    fn session(id: &str, state: SessionState, unread: bool) -> Session {
        Session {
            limits: Default::default(),
            team_limits: Default::default(),
            reconnect: None,
            watchdog_frozen: None,
            stalled_since: None,
            queue_hold: None,
            fast: None,
            switch: Default::default(),
            team: None,
            id: id.into(),
            project_id: "p".into(),
            worktree: None,
            cwd: "C:\\w".into(),
            host_id: "local".into(),
            account_id: None,
            parent_id: None,
            title: format!("title of {id}"),
            creature: "triton".into(),
            auto_named: false,
            agent: AgentKind::Claude,
            mode: SessionMode::Chat,
            state,
            work_status: WorkStatus::InProgress,
            note: String::new(),
            pinned: false,
            ticket: None,
            unread,
            last_seen_seq: None,
            created_at: "2026-11-17T09:00:00Z".into(),
            updated_at: "2026-11-17T09:00:00Z".into(),
            permission_mode: Default::default(),
            model: None,
            effort: None,
            context_usage: None,
            cost_usd: None,
        }
    }

    fn settings() -> Option<Settings> {
        Some(Settings::default())
    }

    // S-UB-11
    #[test]
    fn limit_notification_is_desktop_only_and_localized() {
        let notifier = Notifier::new(false);
        let session = session("demo", SessionState::Working, false);
        let ev = CoreEvent::ResourceLimit {
            session: session.clone(),
            rule: ac_core::hosts::watchdog::Rule::TeamRam,
        };
        assert!(!forward_to_window(&ev), "resource limits are desktop-only");
        assert!(!forward_to_window(&CoreEvent::TerminalBell(
            session.clone()
        )));
        assert!(forward_to_window(&CoreEvent::SessionChanged(
            session.clone()
        )));
        assert!(forward_to_window(&CoreEvent::SessionRemoved {
            id: session.id.clone()
        }));
        for (language, body) in [
            (Language::Vi, "Vượt giới hạn RAM"),
            (Language::En, "RAM limit exceeded"),
        ] {
            assert_eq!(
                toast_for(
                    &notifier,
                    &ev,
                    || Some(Settings {
                        language,
                        ..Default::default()
                    }),
                    Instant::now()
                ),
                Some((session.title.clone(), body.into()))
            );
        }
        let mut disabled = Settings::default();
        disabled.notifications.enabled = false;
        assert!(toast_for(&notifier, &ev, || Some(disabled), Instant::now()).is_none());
        notifier.begin_shutdown();
        assert!(toast_for(&notifier, &ev, settings, Instant::now()).is_none());
        assert_eq!(session.state, SessionState::Working);
    }

    fn kind(got: Option<(NotifyKind, Language)>) -> Option<NotifyKind> {
        got.map(|(kind, _)| kind)
    }

    /// The settings as the service stores them: what the sink reads back on every event, not `Settings::default()`.
    fn stored(patch: SettingsPatch) -> impl Fn() -> Option<Settings> {
        let service =
            SettingsService::new(Arc::new(Db::open_in_memory().unwrap()), Arc::new(NullSink));
        service.set(patch).unwrap();
        move || service.get().ok()
    }

    fn bell_on() -> SettingsPatch {
        SettingsPatch {
            terminal: Some(TerminalSettings {
                bell_notify: true,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    fn bell(id: &str) -> CoreEvent {
        CoreEvent::TerminalBell(session(id, SessionState::Working, false))
    }

    #[test]
    fn no_toast_without_state_change() {
        let n = Notifier::new(false);
        let now = Instant::now();
        let asks = Cell::new(0);
        let prefs = || {
            asks.set(asks.get() + 1);
            settings()
        };
        let working = session("s1", SessionState::Working, false);
        assert!(n.on_session(&working, prefs, now).is_none());
        let ask = session("s1", SessionState::NeedsPermission, true);
        assert_eq!(
            kind(n.on_session(&ask, prefs, now)),
            Some(NotifyKind::Permission)
        );
        // the same state again (a title changed, a message was queued) must not toast twice
        assert!(n.on_session(&ask, prefs, now).is_none());
        // the settings are only read when a state that can earn a toast was entered
        assert_eq!(asks.get(), 1);
    }

    #[test]
    fn a_session_seen_for_the_first_time_counts_as_starting() {
        let n = Notifier::new(false);
        let now = Instant::now();
        let starting = session("new", SessionState::Starting, false);
        assert!(n.on_session(&starting, settings, now).is_none());
        let waiting = session("new", SessionState::WaitingInput, true);
        assert!(n.on_session(&waiting, settings, now).is_none());
        // unseen, and it needs permission at once: that is news
        let odd = session("odd", SessionState::NeedsPermission, true);
        assert_eq!(
            kind(n.on_session(&odd, settings, now)),
            Some(NotifyKind::Permission)
        );
    }

    #[test]
    fn no_toast_for_open_focused_session() {
        let n = Notifier::new(true);
        let now = Instant::now();
        n.set_open_session(Some("s1".into()));
        n.seed(&[session("s1", SessionState::Working, false)]);
        let ask = session("s1", SessionState::NeedsPermission, true);
        assert!(n.on_session(&ask, settings, now).is_none());
        // the window loses focus: the next one for that session is news
        n.set_focused(false, now);
        n.seed(&[session("s1", SessionState::Working, false)]);
        assert_eq!(
            kind(n.on_session(&ask, settings, now)),
            Some(NotifyKind::Permission)
        );
        // another session while the window is focused still toasts
        n.set_focused(true, now);
        n.seed(&[session("s2", SessionState::Working, false)]);
        let other = session("s2", SessionState::NeedsPermission, true);
        assert_eq!(
            kind(n.on_session(&other, settings, now)),
            Some(NotifyKind::Permission)
        );
    }

    #[test]
    fn the_toast_carries_the_language_of_the_settings_and_follows_the_prefs() {
        let n = Notifier::new(false);
        let now = Instant::now();
        n.seed(&[session("s1", SessionState::Working, false)]);
        let en = || {
            Some(Settings {
                language: Language::En,
                ..Settings::default()
            })
        };
        let done = session("s1", SessionState::WaitingInput, true);
        assert_eq!(
            n.on_session(&done, en, now),
            Some((NotifyKind::TurnDone, Language::En))
        );
        n.seed(&[session("s1", SessionState::Working, false)]);
        let off = || {
            Some(Settings {
                notify_turn_done: false,
                ..Settings::default()
            })
        };
        assert!(n.on_session(&done, off, now).is_none());
    }

    // S-NT-1, S-SW-11: the end of a turn that a usage limit stopped toasts as a limit, not as a finished turn.
    #[test]
    fn a_session_that_keeps_a_limit_toasts_as_a_limit() {
        let n = Notifier::new(false);
        n.seed(&[session("s1", SessionState::Working, false)]);
        let mut limited = session("s1", SessionState::WaitingInput, true);
        limited.switch.limit = Some(ac_core::agent_switch::model::LimitHit {
            agent: AgentKind::Claude,
            window: Some("five_hour".into()),
            model: None,
            resets_at: None,
            observed_at: "2026-11-17T09:00:00Z".into(),
        });
        let en = || {
            Some(Settings {
                language: Language::En,
                ..Settings::default()
            })
        };
        assert_eq!(
            toast_for(&n, &CoreEvent::SessionChanged(limited), en, Instant::now()),
            Some(("title of s1".into(), "Hit its usage limit".into()))
        );
    }

    #[test]
    fn unreadable_settings_mean_no_toast_but_the_state_is_still_remembered() {
        let n = Notifier::new(false);
        let now = Instant::now();
        n.seed(&[session("s1", SessionState::Working, false)]);
        let ask = session("s1", SessionState::NeedsPermission, true);
        assert!(n.on_session(&ask, || None, now).is_none());
        // it did change to NeedsPermission, so the same state again is no news
        assert!(n.on_session(&ask, settings, now).is_none());
    }

    // S-NT-2
    #[test]
    fn notify_error_and_exit_use_settings_language_and_wait_for_core() {
        let n = Notifier::new(false);
        let now = Instant::now();
        for (state, expected, language) in [
            (SessionState::Error, NotifyKind::Error, Language::En),
            (SessionState::Exited, NotifyKind::Exited, Language::Vi),
        ] {
            let stopped = session("s1", state, false);
            n.seed(&[session("s1", SessionState::Working, false)]);
            assert_eq!(
                n.on_session(
                    &stopped,
                    || Some(Settings {
                        language,
                        ..Settings::default()
                    }),
                    now,
                ),
                Some((expected, language))
            );

            n.seed(&[session("s1", SessionState::Working, false)]);
            assert!(n.on_session(&stopped, || None, now).is_none());
            assert!(n.on_session(&stopped, settings, now).is_none());
        }
    }

    // S-NT-2
    #[test]
    fn notify_is_silent_during_shutdown() {
        let n = Notifier::new(false);
        n.seed(&[
            session("s1", SessionState::Working, false),
            session("s2", SessionState::Working, false),
        ]);
        n.begin_shutdown();
        for (id, state) in [("s1", SessionState::Error), ("s2", SessionState::Exited)] {
            assert!(n
                .on_session(
                    &session(id, state, false),
                    || panic!("settings read during shutdown"),
                    Instant::now()
                )
                .is_none());
        }
    }

    #[test]
    fn a_removed_session_is_forgotten() {
        let n = Notifier::new(false);
        let now = Instant::now();
        let ask = session("s1", SessionState::NeedsPermission, true);
        n.seed(std::slice::from_ref(&ask));
        assert!(n.on_session(&ask, settings, now).is_none());
        n.forget("s1");
        // gone, then the id is seen again as new: Starting -> NeedsPermission is a change
        assert_eq!(
            kind(n.on_session(&ask, settings, now)),
            Some(NotifyKind::Permission)
        );
    }

    #[test]
    fn focus_within_a_minute_of_a_toast_opens_that_session_once() {
        let n = Notifier::new(false);
        let t0 = Instant::now();
        n.seed(&[session("s1", SessionState::Working, false)]);
        let ask = session("s1", SessionState::NeedsPermission, true);
        assert!(n.on_session(&ask, settings, t0).is_some());
        // losing focus never opens anything
        assert_eq!(n.set_focused(false, t0 + Duration::from_secs(5)), None);
        assert_eq!(
            n.set_focused(true, t0 + Duration::from_secs(59)),
            Some("s1".to_string())
        );
        // a second focus has nothing left to open
        n.set_focused(false, t0 + Duration::from_secs(60));
        assert_eq!(n.set_focused(true, t0 + Duration::from_secs(61)), None);
    }

    #[test]
    fn focus_after_a_minute_opens_nothing_and_the_last_toast_wins() {
        let n = Notifier::new(false);
        let t0 = Instant::now();
        n.seed(&[
            session("s1", SessionState::Working, false),
            session("s2", SessionState::Working, false),
        ]);
        let first = session("s1", SessionState::NeedsPermission, true);
        let second = session("s2", SessionState::NeedsPermission, true);
        n.on_session(&first, settings, t0);
        n.on_session(&second, settings, t0 + Duration::from_secs(10));
        assert_eq!(
            n.set_focused(true, t0 + Duration::from_secs(20)),
            Some("s2".to_string())
        );
        let done = session("s1", SessionState::WaitingInput, true);
        n.on_session(&done, settings, t0 + Duration::from_secs(30));
        n.set_focused(false, t0 + Duration::from_secs(31));
        assert_eq!(n.set_focused(true, t0 + Duration::from_secs(95)), None);
    }

    #[test]
    fn a_toast_that_was_not_earned_leaves_nothing_to_open() {
        let n = Notifier::new(true);
        let t0 = Instant::now();
        n.set_open_session(Some("s1".into()));
        n.seed(&[session("s1", SessionState::Working, false)]);
        let ask = session("s1", SessionState::NeedsPermission, true);
        assert!(n.on_session(&ask, settings, t0).is_none());
        n.set_focused(false, t0);
        assert_eq!(n.set_focused(true, t0 + Duration::from_secs(1)), None);
    }

    // S-SE-9, S-NT-1: the STORED master switch, not the defaults, reaches the rules
    #[test]
    fn the_stored_master_switch_decides_whether_a_permission_event_toasts() {
        let now = Instant::now();
        let ask = session("s1", SessionState::NeedsPermission, true);
        for (enabled, expected) in [(true, Some(NotifyKind::Permission)), (false, None)] {
            let n = Notifier::new(false);
            n.seed(&[session("s1", SessionState::Working, false)]);
            let block = NotificationsSettings {
                enabled,
                ..Default::default()
            };
            let stored = stored(SettingsPatch {
                notifications: Some(block),
                ..Default::default()
            });
            assert_eq!(
                kind(n.on_session(&ask, stored, now)),
                expected,
                "enabled={enabled}"
            );
        }
    }

    // S-SE-9, S-NT-1: the STORED "suppress while focused", not the defaults, reaches the rules
    #[test]
    fn the_stored_suppress_switch_decides_whether_the_open_focused_session_toasts() {
        let now = Instant::now();
        let ask = session("s1", SessionState::NeedsPermission, true);
        for (suppress_when_focused, expected) in
            [(true, None), (false, Some(NotifyKind::Permission))]
        {
            let n = Notifier::new(true);
            n.set_open_session(Some("s1".into()));
            n.seed(&[session("s1", SessionState::Working, false)]);
            let block = NotificationsSettings {
                suppress_when_focused,
                ..Default::default()
            };
            let stored = stored(SettingsPatch {
                notifications: Some(block),
                ..Default::default()
            });
            assert_eq!(
                kind(n.on_session(&ask, stored, now)),
                expected,
                "suppress_when_focused={suppress_when_focused}"
            );
        }
    }

    // S-NT-1
    #[test]
    fn a_session_event_earns_the_toast_text_of_its_kind_and_other_events_none() {
        let n = Notifier::new(false);
        let now = Instant::now();
        n.seed(&[session("s1", SessionState::Working, false)]);
        let ask = CoreEvent::SessionChanged(session("s1", SessionState::NeedsPermission, true));
        assert_eq!(
            toast_for(&n, &ask, settings, now),
            Some(("title of s1".into(), "Cần bạn cho phép".into()))
        );
        let removed = CoreEvent::SessionRemoved { id: "s1".into() };
        assert_eq!(toast_for(&n, &removed, settings, now), None);
    }

    // S-NT-1, S-SE-9 (notifications.5): the terminal's own switch is off by default
    #[test]
    fn a_terminal_bell_toasts_with_the_session_title_only_when_its_switch_is_on() {
        let n = Notifier::new(false);
        let t0 = Instant::now();
        // off by default: nothing is shown, and that does not use up the ten seconds
        assert_eq!(toast_for(&n, &bell("s1"), settings, t0), None);
        assert_eq!(
            toast_for(&n, &bell("s1"), stored(bell_on()), t0),
            Some(("title of s1".into(), "Terminal đã phát tiếng chuông".into()))
        );
        let english = stored(SettingsPatch {
            language: Some(Language::En),
            ..bell_on()
        });
        assert_eq!(
            toast_for(&Notifier::new(false), &bell("s2"), english, t0),
            Some(("title of s2".into(), "Rang the terminal bell".into()))
        );
    }

    // S-NT-1: a `cat` of a file full of BEL must not flood the Action Center
    #[test]
    fn a_session_earns_one_bell_toast_in_ten_seconds_and_a_flood_does_not_read_the_settings() {
        let n = Notifier::new(false);
        let t0 = Instant::now();
        let on = stored(bell_on());
        let reads = Cell::new(0);
        let counted = || {
            reads.set(reads.get() + 1);
            on()
        };
        assert!(toast_for(&n, &bell("s1"), counted, t0).is_some());
        for ms in [0, 1, 500, 9_999] {
            let at = t0 + Duration::from_millis(ms);
            assert_eq!(toast_for(&n, &bell("s1"), counted, at), None, "{ms} ms");
        }
        assert_eq!(
            reads.get(),
            1,
            "a bell inside the ten seconds reads nothing"
        );
        // another session has its own ten seconds
        let at = t0 + Duration::from_millis(500);
        assert!(toast_for(&n, &bell("s2"), counted, at).is_some());
        // they are over: the next bell toasts, and the following ten seconds count from it
        assert!(toast_for(&n, &bell("s1"), counted, t0 + Duration::from_secs(10)).is_some());
        let at = t0 + Duration::from_secs(15);
        assert_eq!(toast_for(&n, &bell("s1"), counted, at), None);
        // a removed session starts over
        n.forget("s1");
        let at = t0 + Duration::from_secs(16);
        assert!(toast_for(&n, &bell("s1"), counted, at).is_some());
    }

    // S-NT-1, S-SE-9: the same gate as the other kinds, with the stored switches
    #[test]
    fn a_bell_in_the_open_session_of_the_focused_window_is_silent_unless_the_switches_say_otherwise(
    ) {
        let t0 = Instant::now();
        let in_view = || {
            let n = Notifier::new(true);
            n.set_open_session(Some("s1".into()));
            n
        };
        let with = |notifications: NotificationsSettings| {
            stored(SettingsPatch {
                notifications: Some(notifications),
                ..bell_on()
            })
        };
        assert_eq!(
            toast_for(&in_view(), &bell("s1"), stored(bell_on()), t0),
            None
        );
        let not_suppressed = NotificationsSettings {
            suppress_when_focused: false,
            ..Default::default()
        };
        assert!(toast_for(&in_view(), &bell("s1"), with(not_suppressed), t0).is_some());
        // another session of the focused window, and the same one once the window is elsewhere
        assert!(toast_for(&in_view(), &bell("s2"), stored(bell_on()), t0).is_some());
        let away = in_view();
        away.set_focused(false, t0);
        assert!(toast_for(&away, &bell("s1"), stored(bell_on()), t0).is_some());
        // the master switch beats the terminal's
        let off = NotificationsSettings {
            enabled: false,
            ..Default::default()
        };
        assert_eq!(
            toast_for(&Notifier::new(false), &bell("s1"), with(off), t0),
            None
        );
    }

    // S-NT-1: a click on a toast is the window taking focus soon after it
    #[test]
    fn focus_soon_after_a_bell_toast_opens_that_terminal_session() {
        let n = Notifier::new(false);
        let t0 = Instant::now();
        assert!(toast_for(&n, &bell("s1"), stored(bell_on()), t0).is_some());
        assert_eq!(
            n.set_focused(true, t0 + Duration::from_secs(5)),
            Some("s1".to_string())
        );
    }

    // S-NT-2
    #[test]
    fn a_bell_is_silent_during_shutdown() {
        let n = Notifier::new(false);
        n.begin_shutdown();
        let got = toast_for(
            &n,
            &bell("s1"),
            || panic!("settings read during shutdown"),
            Instant::now(),
        );
        assert_eq!(got, None);
    }

    #[test]
    fn test_notification_text_follows_the_language() {
        assert_eq!(
            test_text(Language::System),
            test_text(Language::System.resolved())
        );
        assert_eq!(
            test_text(Language::En),
            ("Termplex".to_string(), "Test notification".to_string())
        );
        let vi = test_text(Language::Vi);
        assert_eq!(vi.0, "Termplex");
        assert!(vi.1.starts_with("Thông báo"), "{}", vi.1);
    }

    // PERF.md soak: every toast left about three handles in the app (+4 000 in 5 minutes of turn-done toasts). These go
    // straight to the Action Center (no popup) under a test id, and are cleared after.
    #[test]
    fn toasts_leave_no_handles_behind() {
        use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};
        let handles = || {
            let mut count = 0;
            // SAFETY: the pseudo handle of this process and a valid out pointer.
            unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }.unwrap();
            count
        };
        let id = HSTRING::from("com.agentconsole.test");
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id).unwrap();
        let send = || {
            let toast = toast("soak <b> & co", "Đã xong lượt").unwrap();
            toast.SetSuppressPopup(true).unwrap();
            notifier.Show(&toast).unwrap();
        };
        send();
        let before = handles();
        for _ in 0..100 {
            send();
        }
        let after = handles();
        let _ = ToastNotificationManager::History().and_then(|history| history.ClearWithId(&id));
        assert!(
            after < before + 10,
            "{before} -> {after} handles after 100 toasts"
        );
        let xml = toast("soak <b> & co", "x")
            .unwrap()
            .Content()
            .unwrap()
            .GetXml()
            .unwrap();
        assert!(xml.to_string().contains("soak &lt;b&gt; &amp; co"), "{xml}");
    }
}
