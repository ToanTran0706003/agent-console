pub use crate::model::NotifyKind;
use crate::model::{Language, SessionState};
use crate::settings_blocks::{NotificationsSettings, TerminalSettings};

pub struct NotifyPrefs {
    pub permission: bool,
    pub turn_done: bool,
}

/// True when no toast is due whatever happened: notifications are off, or the window is on the very session the toast
/// would be about and the user asked not to be told about what they can see (S-SE-9).
fn silenced(
    window_focused: bool,
    open_session: Option<&str>,
    session_id: &str,
    settings: &NotificationsSettings,
) -> bool {
    !settings.enabled
        || (settings.suppress_when_focused && window_focused && open_session == Some(session_id))
}

/// `limited`: the session keeps a usage limit (`Session.switch.limit`), so a finished turn toasts as `Limit`
/// (S-SW-11).
#[allow(clippy::too_many_arguments)]
pub fn should_notify(
    prev: SessionState,
    next: SessionState,
    unread: bool,
    limited: bool,
    window_focused: bool,
    open_session: Option<&str>,
    session_id: &str,
    prefs: &NotifyPrefs,
    settings: &NotificationsSettings,
) -> Option<NotifyKind> {
    use SessionState::{Error, Exited, NeedsPermission, WaitingInput, Working};

    if prev == next || silenced(window_focused, open_session, session_id, settings) {
        return None;
    }
    if next == NeedsPermission && prefs.permission {
        return Some(NotifyKind::Permission);
    }
    if next == WaitingInput
        && matches!(prev, Working | NeedsPermission)
        && unread
        && prefs.turn_done
    {
        return Some(if limited {
            NotifyKind::Limit
        } else {
            NotifyKind::TurnDone
        });
    }
    match next {
        Error if settings.session_error => Some(NotifyKind::Error),
        Exited if settings.session_exited => Some(NotifyKind::Exited),
        _ => None,
    }
}

/// A terminal session rang its bell (`notifications.5`, S-NT-1): a toast when the terminal's own switch is on, under
/// the gate of the other kinds. A bell is no state change, so there is no `prev` and `next`.
pub fn should_notify_bell(
    terminal: &TerminalSettings,
    window_focused: bool,
    open_session: Option<&str>,
    session_id: &str,
    settings: &NotificationsSettings,
) -> Option<NotifyKind> {
    (terminal.bell_notify && !silenced(window_focused, open_session, session_id, settings))
        .then_some(NotifyKind::Bell)
}

pub fn notification_text(kind: NotifyKind, lang: Language, title: &str) -> (String, String) {
    let body = match (kind, lang.resolved()) {
        (NotifyKind::Permission, Language::Vi) => "Cần bạn cho phép",
        (NotifyKind::Permission, Language::En | Language::System) => "Needs your permission",
        (NotifyKind::TurnDone, Language::Vi) => "Đã xong lượt, đang chờ bạn",
        (NotifyKind::TurnDone, Language::En | Language::System) => {
            "Finished its turn and is waiting for you"
        }
        (NotifyKind::Error, Language::Vi) => "Gặp lỗi và đã dừng",
        (NotifyKind::Error, Language::En | Language::System) => "Stopped with an error",
        (NotifyKind::Exited, Language::Vi) => "Đã thoát",
        (NotifyKind::Exited, Language::En | Language::System) => "Has exited",
        (NotifyKind::Bell, Language::Vi) => "Terminal đã phát tiếng chuông",
        (NotifyKind::Bell, Language::En | Language::System) => "Rang the terminal bell",
        (NotifyKind::Limit, Language::Vi) => "Đã hết hạn mức",
        (NotifyKind::Limit, Language::En | Language::System) => "Hit its usage limit",
    };
    (title.into(), body.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Language;
    use crate::model::SessionState::*;

    // S-SE-8: the persisted System choice must work for every notification kind.
    #[test]
    fn se_system_language_notification_text() {
        let language: Language = serde_json::from_str("\"system\"").unwrap();
        for kind in [
            NotifyKind::Permission,
            NotifyKind::TurnDone,
            NotifyKind::Error,
            NotifyKind::Exited,
            NotifyKind::Limit,
        ] {
            let text = notification_text(kind, language, "Session");
            assert_eq!(
                text,
                notification_text(kind, language.resolved(), "Session")
            );
            assert!(
                text == notification_text(kind, Language::Vi, "Session")
                    || text == notification_text(kind, Language::En, "Session")
            );
        }
    }

    fn should_notify(
        prev: SessionState,
        next: SessionState,
        unread: bool,
        window_focused: bool,
        open_session: Option<&str>,
        session_id: &str,
        prefs: &NotifyPrefs,
    ) -> Option<NotifyKind> {
        super::should_notify(
            prev,
            next,
            unread,
            false,
            window_focused,
            open_session,
            session_id,
            prefs,
            &NotificationsSettings::default(),
        )
    }

    // S-SE-9
    #[test]
    fn se_notifications_rule_table() {
        for enabled in [false, true] {
            for suppress_when_focused in [false, true] {
                for focused in [false, true] {
                    for open in [None, Some("s1"), Some("other")] {
                        for permission in [false, true] {
                            for turn_done in [false, true] {
                                let block = NotificationsSettings {
                                    enabled,
                                    suppress_when_focused,
                                    ..Default::default()
                                };
                                let prefs = NotifyPrefs {
                                    permission,
                                    turn_done,
                                };
                                let allowed = enabled
                                    && !(suppress_when_focused && focused && open == Some("s1"));
                                for (next, expected) in [
                                    (
                                        NeedsPermission,
                                        (allowed && permission).then_some(NotifyKind::Permission),
                                    ),
                                    (
                                        WaitingInput,
                                        (allowed && turn_done).then_some(NotifyKind::TurnDone),
                                    ),
                                ] {
                                    assert_eq!(super::should_notify(Working, next, true, false, focused, open, "s1", &prefs, &block), expected,
                                        "enabled={enabled} suppress={suppress_when_focused} focused={focused} open={open:?}");
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    const P: NotifyPrefs = NotifyPrefs {
        permission: true,
        turn_done: true,
    };

    // S-NT-2
    #[test]
    fn notify_when_a_session_errors_or_exits() {
        for (prev, next, expected) in [
            (Working, Error, "error"),
            (WaitingInput, Error, "error"),
            (Working, Exited, "exited"),
        ] {
            let kind = should_notify(prev, next, false, false, None, "s1", &P);
            assert_eq!(serde_json::to_value(kind).unwrap(), expected);
        }
    }

    // S-NT-2
    #[test]
    fn notify_error_and_exit_follow_their_own_switch_and_focus() {
        for enabled in [false, true] {
            for suppress_when_focused in [false, true] {
                for (focused, open) in [
                    (false, Some("s1")),
                    (true, Some("s1")),
                    (true, Some("other")),
                    (true, None),
                ] {
                    for (session_error, session_exited) in
                        [(false, false), (false, true), (true, false), (true, true)]
                    {
                        let block = NotificationsSettings {
                            enabled,
                            suppress_when_focused,
                            session_error,
                            session_exited,
                        };
                        let allowed =
                            enabled && !(suppress_when_focused && focused && open == Some("s1"));
                        for (prev, next, expected) in [
                            (
                                Working,
                                Error,
                                (allowed && session_error).then_some(NotifyKind::Error),
                            ),
                            (
                                WaitingInput,
                                Error,
                                (allowed && session_error).then_some(NotifyKind::Error),
                            ),
                            (
                                Working,
                                Exited,
                                (allowed && session_exited).then_some(NotifyKind::Exited),
                            ),
                            (Error, Error, None),
                            (Exited, Exited, None),
                        ] {
                            assert_eq!(
                                super::should_notify(
                                    prev, next, false, false, focused, open, "s1", &P, &block
                                ),
                                expected,
                                "{prev:?} -> {next:?}, {block:?}, focused={focused} open={open:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    // S-NT-1
    #[test]
    fn notifies_permission_when_unfocused() {
        assert_eq!(
            should_notify(Working, NeedsPermission, false, false, Some("s1"), "s1", &P),
            Some(NotifyKind::Permission)
        );
    }

    // S-NT-1
    #[test]
    fn no_toast_for_open_focused_session() {
        assert_eq!(
            should_notify(Working, NeedsPermission, true, true, Some("s1"), "s1", &P),
            None
        );
        assert_eq!(
            should_notify(Working, NeedsPermission, true, true, Some("s2"), "s1", &P),
            Some(NotifyKind::Permission)
        );
        assert_eq!(
            should_notify(Working, WaitingInput, true, true, Some("s1"), "s1", &P),
            None
        );
        assert_eq!(
            should_notify(Working, WaitingInput, true, true, None, "s1", &P),
            Some(NotifyKind::TurnDone)
        );
    }

    // S-NT-1
    #[test]
    fn no_toast_without_state_change() {
        assert_eq!(
            should_notify(
                NeedsPermission,
                NeedsPermission,
                true,
                false,
                None,
                "s1",
                &P
            ),
            None
        );
        assert_eq!(
            should_notify(WaitingInput, WaitingInput, true, false, None, "s1", &P),
            None
        );
    }

    // S-NT-1, S-SW-11: a turn that a usage limit ended toasts as a limit, under the same switch as a finished turn.
    #[test]
    fn a_limited_turn_toasts_as_a_limit() {
        let settings = NotificationsSettings::default();
        let toast = |limited: bool, prefs: &NotifyPrefs| {
            super::should_notify(
                Working,
                WaitingInput,
                true,
                limited,
                false,
                None,
                "s",
                prefs,
                &settings,
            )
        };
        assert_eq!(toast(true, &P), Some(NotifyKind::Limit));
        assert_eq!(toast(false, &P), Some(NotifyKind::TurnDone));
        let turn_off = NotifyPrefs {
            permission: true,
            turn_done: false,
        };
        assert_eq!(toast(true, &turn_off), None);
        assert_eq!(
            notification_text(NotifyKind::Limit, Language::Vi, "UAT-95"),
            ("UAT-95".into(), "Đã hết hạn mức".into())
        );
        assert_eq!(
            notification_text(NotifyKind::Limit, Language::En, "UAT-95"),
            ("UAT-95".into(), "Hit its usage limit".into())
        );
    }

    #[test]
    fn turn_done_needs_unread_and_prior_work() {
        assert_eq!(
            should_notify(Working, WaitingInput, true, false, None, "s1", &P),
            Some(NotifyKind::TurnDone)
        );
        assert_eq!(
            should_notify(NeedsPermission, WaitingInput, true, false, None, "s1", &P),
            Some(NotifyKind::TurnDone)
        );
        assert_eq!(
            should_notify(Working, WaitingInput, false, false, None, "s1", &P),
            None
        );
        for prev in [Starting, Error, Done, Sleeping, Exited] {
            assert_eq!(
                should_notify(prev, WaitingInput, true, false, None, "s1", &P),
                None
            );
        }
        for next in [Starting, Working, Done, Sleeping] {
            assert_eq!(
                should_notify(Working, next, true, false, None, "s1", &P),
                None
            );
        }
    }

    #[test]
    fn prefs_switch_kinds_off() {
        let off = NotifyPrefs {
            permission: false,
            turn_done: false,
        };
        assert_eq!(
            should_notify(Working, NeedsPermission, true, false, None, "s1", &off),
            None
        );
        assert_eq!(
            should_notify(Working, WaitingInput, true, false, None, "s1", &off),
            None
        );
        let permission_only = NotifyPrefs {
            permission: true,
            turn_done: false,
        };
        assert_eq!(
            should_notify(
                Working,
                NeedsPermission,
                false,
                false,
                None,
                "s1",
                &permission_only
            ),
            Some(NotifyKind::Permission)
        );
        assert_eq!(
            should_notify(
                Working,
                WaitingInput,
                true,
                false,
                None,
                "s1",
                &permission_only
            ),
            None
        );
        let turn_only = NotifyPrefs {
            permission: false,
            turn_done: true,
        };
        assert_eq!(
            should_notify(
                Working,
                NeedsPermission,
                true,
                false,
                None,
                "s1",
                &turn_only
            ),
            None
        );
        assert_eq!(
            should_notify(Working, WaitingInput, true, false, None, "s1", &turn_only),
            Some(NotifyKind::TurnDone)
        );
    }

    // S-NT-1, S-SE-9: the bell is gated like the other kinds, and by the terminal's own switch as well
    #[test]
    fn bell_notifies_only_with_both_switches_on_and_the_session_not_in_view() {
        for bell_notify in [false, true] {
            for enabled in [false, true] {
                for suppress_when_focused in [false, true] {
                    for focused in [false, true] {
                        for open in [None, Some("s1"), Some("other")] {
                            let terminal = TerminalSettings {
                                bell_notify,
                                ..Default::default()
                            };
                            let block = NotificationsSettings {
                                enabled,
                                suppress_when_focused,
                                ..Default::default()
                            };
                            let in_view = focused && open == Some("s1");
                            let expected =
                                (bell_notify && enabled && !(suppress_when_focused && in_view))
                                    .then_some(NotifyKind::Bell);
                            assert_eq!(
                                should_notify_bell(&terminal, focused, open, "s1", &block),
                                expected,
                                "bell_notify={bell_notify} enabled={enabled} suppress={suppress_when_focused} focused={focused} open={open:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    // S-NT-1, S-NT-2
    #[test]
    fn notification_text_follows_language() {
        for (kind, vi, en) in [
            (
                NotifyKind::Permission,
                "Cần bạn cho phép",
                "Needs your permission",
            ),
            (
                NotifyKind::TurnDone,
                "Đã xong lượt, đang chờ bạn",
                "Finished its turn and is waiting for you",
            ),
            (
                NotifyKind::Error,
                "Gặp lỗi và đã dừng",
                "Stopped with an error",
            ),
            (NotifyKind::Exited, "Đã thoát", "Has exited"),
            (
                NotifyKind::Bell,
                "Terminal đã phát tiếng chuông",
                "Rang the terminal bell",
            ),
        ] {
            assert_eq!(
                notification_text(kind, Language::Vi, "UAT-95"),
                ("UAT-95".into(), vi.into())
            );
            assert_eq!(
                notification_text(kind, Language::En, "UAT-95"),
                ("UAT-95".into(), en.into())
            );
        }
    }
}
