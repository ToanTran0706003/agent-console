pub use crate::model::NotifyKind;
use crate::model::{Language, SessionState};

pub struct NotifyPrefs {
    pub permission: bool,
    pub turn_done: bool,
}

pub fn should_notify(
    prev: SessionState,
    next: SessionState,
    unread: bool,
    window_focused: bool,
    open_session: Option<&str>,
    session_id: &str,
    prefs: &NotifyPrefs,
) -> Option<NotifyKind> {
    use SessionState::{NeedsPermission, WaitingInput, Working};

    if prev == next || (window_focused && open_session == Some(session_id)) {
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
        return Some(NotifyKind::TurnDone);
    }
    None
}

pub fn notification_text(kind: NotifyKind, lang: Language, title: &str) -> (String, String) {
    let body = match (kind, lang) {
        (NotifyKind::Permission, Language::Vi) => "Cần bạn cho phép",
        (NotifyKind::Permission, Language::En) => "Needs your permission",
        (NotifyKind::TurnDone, Language::Vi) => "Đã xong lượt, đang chờ bạn",
        (NotifyKind::TurnDone, Language::En) => "Finished its turn and is waiting for you",
    };
    (title.into(), body.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Language;
    use crate::model::SessionState::*;

    const P: NotifyPrefs = NotifyPrefs {
        permission: true,
        turn_done: true,
    };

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
        for next in [Starting, Working, Error, Done, Sleeping, Exited] {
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

    #[test]
    fn text_follows_language() {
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
