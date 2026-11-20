use std::path::Path;

use super::{
    evidence,
    model::{MeetingMessage, MeetingTarget},
};
use crate::db::{meeting::discussion_accepts_messages, Db};
use crate::{CoreError, Result};

const MAX_TEXT_BYTES: usize = 64 * 1024;

pub fn post(
    db: &Db,
    data_dir: &Path,
    meeting_id: &str,
    target: MeetingTarget,
    text: &str,
    attachments: &[String],
) -> Result<MeetingMessage> {
    if text.len() > MAX_TEXT_BYTES || (text.trim().is_empty() && attachments.is_empty()) {
        return Err(CoreError::Invalid(
            "meeting message is empty or too long".into(),
        ));
    }
    let meeting = db.meeting_get(meeting_id)?;
    if !discussion_accepts_messages(meeting.state) {
        return Err(CoreError::Conflict(
            "meeting discussion is closed to messages".into(),
        ));
    }
    if matches!(&target, MeetingTarget::Peer { agent } if !meeting.peers.iter().any(|peer| peer.agent == *agent))
    {
        return Err(CoreError::Invalid("invalid meeting message target".into()));
    }

    let staged = evidence::stage(data_dir, meeting_id, attachments)?;
    match db.message_enqueue(meeting_id, &target, text, &staged) {
        Ok(message) => Ok(message),
        Err(error) => Err(evidence::cleanup_error(
            error,
            evidence::discard_staged(data_dir, meeting_id, &staged),
        )),
    }
}

/// The caller checks that both answers are complete before crossing the boundary.
pub fn deliver_due(
    db: &Db,
    data_dir: &Path,
    meeting_id: &str,
    boundary_round: u32,
) -> Result<Vec<MeetingMessage>> {
    db.deliver_meeting_messages(data_dir, meeting_id, boundary_round)
}

pub fn mark_unanswered(db: &Db, meeting_id: &str) -> Result<u32> {
    db.unanswered_meeting_messages(meeting_id)
}
