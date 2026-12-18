use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ErrorCode {
    Io,
    Database,
    Git,
    NotFound,
    Conflict,
    Invalid,
    Process,
    Timeout,
    Internal,
    AccountConfigMissing,
    AccountConfigParentTraversal,
    // a launch setting names the login folder of a managed account's launch (S-AC-2)
    AccountEnvOverride,
    AccountExists,
    // a sign-in in a folder Termplex did not make (S-AC-14)
    AccountFolderNotOwned,
    AccountLabelEmpty,
    AccountProviderMismatch,
    AccountRemoving,
    // a launch or a selection on an account that is not signed in (S-AC-17)
    AccountSignedOut,
    ArchiveFailed,
    AttachmentNotFile,
    BaseRefMissing,
    BlankSessionHasNoAgent,
    BlankTerminalCannotLead,
    BranchCheckedOut,
    BranchExists,
    BranchPrefixInvalid,
    BranchPrefixRequired,
    BranchPrefixUnsafeCharacters,
    ClaudeAccountExists,
    CliMissing,
    // a Codex sign-in as an account already added: the same e-mail and workspace (S-AC-3)
    CodexAccountExists,
    CodexRecipeUnsupported,
    CommitMessageEmpty,
    CommitReviewChanged,
    CommitUndoBranchMoved,
    CommitUndoDetached,
    CommitUndoUnavailable,
    CompactionUnavailable,
    ConversationLookupFailed,
    ConversationLookupNeedsAgent,
    ConversationLookupRefused,
    ConversationReferenceRefused,
    CustomRecipeDisabled,
    DirectoryJunctionFailed,
    DirectoryJunctionRequiresWindows,
    DraftAgentFailed,
    DraftAgentResultMissing,
    DraftAgentStdinUnavailable,
    DraftAgentTimedOut,
    FolderExists,
    FolderMissing,
    GitChangesRefreshFailed,
    GitMissing,
    GitRefStartsWithDash,
    HostAlreadyExists,
    HostBusy,
    HostInUse,
    HostProtocolNewer,
    HostReplaced,
    HostUnavailable,
    HostUnreachable,
    HostWorkFolderInUse,
    ImageTooLarge,
    InvalidBaseUpstream,
    InvalidConversationResponse,
    InvalidDraftAgentJson,
    InvalidGitUrl,
    InvalidHostTarget,
    SshEndpointInvalid,
    InvalidHostWorkFolder,
    InvalidProjectName,
    InvalidRecipeAgentJson,
    InvalidTerminalWorkerTask,
    InvalidTicketPattern,
    LastLocation,
    LastRepository,
    LaunchArgRefused,
    LedgerNotConfigured,
    LedgerPathOutsideProject,
    LinkedDestinationOutsideWorktree,
    LinkedPathContainsWorktree,
    LinkedSourceOutsideRepo,
    // a local branch of a remote-only branch's name at another commit (S-CW-10)
    LocalBranchDiffers,
    LocalHostAlwaysOn,
    LocalHostHasNoWorkFolder,
    LocalHostRequired,
    LocalHostUsesLocalRepo,
    LocalProjectRootMissing,
    LocalRepositoryMissing,
    LocalWorktreeRequired,
    ModelControlsUnavailable,
    NotGitRepository,
    NotMultiGitRepository,
    NotSignedIn,
    NotSingleGitRepository,
    OpenFolderFailed,
    OpenInLaunchFailed,
    OpenInProgramMissing,
    PathMissing,
    PathNotFile,
    PathNotFolder,
    PathOutsideWorktree,
    ProjectAddEmpty,
    ProjectConfigInvalid,
    ProjectFolderOnly,
    ProjectNameRequired,
    ProjectNameTaken,
    ProjectRepositoryChanged,
    PtyAlreadyAlive,
    PtyExited,
    PtyInputFailed,
    PtyInputStalled,
    InputRefusedPrompt,
    PtyNotAttached,
    PtyNotFound,
    PtyStartCancelled,
    // "Sign in again" as another person (S-AC-4): the detail names who signed in and the account
    ReauthOtherAccount,
    RecipeAgentEmptyResult,
    RecipeAgentFailed,
    RecipeAgentJobFailed,
    RecipeAgentMissing,
    RecipeAgentResultMissing,
    RecipeAgentStdinUnavailable,
    RecipeAgentTimedOut,
    RemoteCommitUndoUncertain,
    RemoteCommitUncertain,
    RemoteGitOperationRefused,
    RemoteIndexWriteUncertain,
    RemoteHostPreflightFailed,
    RemoteRepositoryInvalid,
    RemoteRepositoryPathMissing,
    RemoteRepositoryRequired,
    RemoteTerminalRefused,
    RemoteTerminalStartupUnavailable,
    RemoteTmuxTerminalMissing,
    RepositoryAlreadyAdded,
    RepositoryInUse,
    RepositoryLocationTaken,
    SessionBusy,
    SessionChangedDuringDeletion,
    SessionIsNotTeamLead,
    SessionModeUnavailable,
    SessionModelControlsUnavailable,
    SessionWorktreeMissing,
    SourceControlAiDisabled,
    SshKeyCleanupFailed,
    SshKeyExists,
    SshKeyRefusalCleanupFailed,
    SshKeyRefused,
    TeamLeadMissing,
    TeamServiceUnavailable,
    TerminalAlreadyAttached,
    TerminalLimit,
    TerminalWorkerNotRunning,
    TicketMissing,
    UnknownHostKind,
    UnknownOpenIn,
    UnknownProjectColor,
    UnknownProjectKind,
    UnknownTranscriptReadOnly,
    VsCodeCliMissing,
    VsCodeLaunchFailed,
    VsCodeNoExitCode,
    VsCodeOpenFailed,
    VsCodeRemoteOpenFailed,
    WorkerBypassRefused,
    // a delete that would drop commits on no branch (S-SB-7)
    WorktreeCommitsOnNoBranch,
    WorktreeDirty,
    // a delete that would lose files Git ignores and the user has not seen (S-SB-7)
    WorktreeHasLocalFiles,
    WorktreeCleanupPending,
    WorktreeRootNotAbsolute,
    WorktreeScriptFailed,
    WorktreeScriptUnavailable,
    WslChangesHostNotRunning,
    WslFilesHostNotRunning,
    SshFilesUnsupported,
    WatchdogLocalUnsupported,
    WatchdogProcessesChanged,
    StorageSpace,
    ImageRefused,
    ImageMissing,
}

/// Every failure `ac-core` can report. Display preserves the original detail.
#[derive(Error, Debug)]
pub enum CoreError {
    #[error("remote command deadline exceeded")]
    DeadlineExceeded,
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("git: {0}")]
    Git(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Process(String),
    #[error("{detail}")]
    Coded { code: ErrorCode, detail: String },
}

impl ErrorCode {
    /// A `Conflict`, or a specific code that replaced one (callers that skipped any conflict before T08a still do).
    pub fn is_conflict(self) -> bool {
        matches!(
            self,
            ErrorCode::Conflict
                | ErrorCode::AccountRemoving
                | ErrorCode::AccountExists
                | ErrorCode::ClaudeAccountExists
                | ErrorCode::CodexAccountExists
                | ErrorCode::HostAlreadyExists
                | ErrorCode::HostInUse
                | ErrorCode::SshKeyExists
                | ErrorCode::HostBusy
                | ErrorCode::RepositoryAlreadyAdded
                | ErrorCode::RepositoryInUse
                | ErrorCode::RepositoryLocationTaken
                | ErrorCode::LastLocation
                | ErrorCode::LastRepository
                | ErrorCode::FolderExists
                | ErrorCode::ProjectNameTaken
                | ErrorCode::PtyAlreadyAlive
                | ErrorCode::PtyStartCancelled
                | ErrorCode::ProjectRepositoryChanged
                | ErrorCode::TerminalAlreadyAttached
                | ErrorCode::TerminalWorkerNotRunning
        )
    }
}

impl CoreError {
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::DeadlineExceeded => ErrorCode::Timeout,
            Self::Io(_) => ErrorCode::Io,
            Self::Db(_) => ErrorCode::Database,
            Self::Git(_) => ErrorCode::Git,
            Self::NotFound(_) => ErrorCode::NotFound,
            Self::Conflict(_) => ErrorCode::Conflict,
            Self::Invalid(_) => ErrorCode::Invalid,
            Self::Process(_) => ErrorCode::Process,
            Self::Coded { code, .. } => *code,
        }
    }

    pub fn coded(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self::Coded {
            code,
            detail: detail.into(),
        }
    }
}

/// The archive runner records the outcome without retaining child-process output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS, Error)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum ArchiveError {
    #[error("Archive script failed (exit code {code}).")]
    ExitCode { code: i32 },
    #[error("Archive script failed (no exit code).")]
    NoExitCode,
    #[error("Archive script timed out.")]
    TimedOut,
    #[error("Archive script could not start.")]
    Unavailable,
    #[error("Archive script result could not be read.")]
    Unreadable,
    #[error("Archive script outcome was not recorded.")]
    Interrupted,
}

pub fn ipc_error(e: &CoreError) -> String {
    let code = serde_json::to_string(&e.code()).expect("ErrorCode serializes as a string");
    format!("[{}] {e}", code.trim_matches('"'))
}

pub type Result<T> = std::result::Result<T, CoreError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_that_replaced_a_conflict_still_read_as_one() {
        for code in [
            ErrorCode::Conflict,
            ErrorCode::AccountRemoving,
            ErrorCode::TerminalAlreadyAttached,
            ErrorCode::PtyAlreadyAlive,
            ErrorCode::PtyStartCancelled,
            ErrorCode::ProjectRepositoryChanged,
            ErrorCode::HostBusy,
        ] {
            assert!(
                code.is_conflict(),
                "{code:?} was a CoreError::Conflict before T08a"
            );
        }
        assert!(!ErrorCode::Invalid.is_conflict());
        assert!(!ErrorCode::PtyNotFound.is_conflict());
    }

    // S-GL-13
    #[test]
    fn every_core_error_has_a_code() {
        for (error, expected) in [
            (CoreError::Io(std::io::Error::other("test")), ErrorCode::Io),
            (
                CoreError::Db(rusqlite::Error::InvalidQuery),
                ErrorCode::Database,
            ),
            (CoreError::Git("test".into()), ErrorCode::Git),
            (CoreError::NotFound("test".into()), ErrorCode::NotFound),
            (CoreError::Conflict("test".into()), ErrorCode::Conflict),
            (CoreError::Invalid("test".into()), ErrorCode::Invalid),
            (CoreError::Process("test".into()), ErrorCode::Process),
            (CoreError::DeadlineExceeded, ErrorCode::Timeout),
            (
                CoreError::coded(ErrorCode::ProjectNameTaken, "test"),
                ErrorCode::ProjectNameTaken,
            ),
        ] {
            assert_eq!(error.code(), expected, "{error}");
        }
    }

    // S-GL-13
    #[test]
    fn ipc_error_format() {
        let error = CoreError::coded(ErrorCode::ProjectNameTaken, "A project already exists");
        assert_eq!(
            ipc_error(&error),
            "[project_name_taken] A project already exists"
        );
        assert_eq!(ipc_error(&CoreError::Git("test".into())), "[git] git: test");
    }
}
