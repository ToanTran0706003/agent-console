import type { ErrorCode } from "../bindings/ErrorCode";
import type { ArchiveError } from "../bindings/ArchiveError";
import { t, type Key } from "../i18n";
import { dbErrorTitleKey, isDbError } from "./dbError";

export type DescribedError = { code: ErrorCode | null; title: string; detail: string; explanation?: string };

const TITLES: Record<ErrorCode, Key> = {
  io: "error.code.io",
  database: "error.code.database",
  git: "error.code.git",
  not_found: "error.code.not_found",
  conflict: "error.code.conflict",
  invalid: "error.code.invalid",
  process: "error.code.process",
  timeout: "error.code.timeout",
  internal: "error.code.internal",
  account_config_missing: "error.code.account_config_missing",
  account_config_parent_traversal: "error.code.account_config_parent_traversal",
  account_env_override: "error.code.account_env_override",
  account_exists: "error.code.account_exists",
  account_folder_not_owned: "error.code.account_folder_not_owned",
  account_label_empty: "error.code.account_label_empty",
  account_provider_mismatch: "error.code.account_provider_mismatch",
  account_removing: "error.code.account_removing",
  account_signed_out: "error.code.account_signed_out",
  archive_failed: "error.code.archive_failed",
  attachment_not_file: "error.code.attachment_not_file",
  base_ref_missing: "error.code.base_ref_missing",
  blank_session_has_no_agent: "error.code.blank_session_has_no_agent",
  blank_terminal_cannot_lead: "error.code.blank_terminal_cannot_lead",
  branch_checked_out: "error.code.branch_checked_out",
  branch_exists: "error.code.branch_exists",
  branch_prefix_invalid: "error.code.branch_prefix_invalid",
  branch_prefix_required: "error.code.branch_prefix_required",
  branch_prefix_unsafe_characters: "error.code.branch_prefix_unsafe_characters",
  claude_account_exists: "error.code.claude_account_exists",
  cli_missing: "error.code.cli_missing",
  codex_account_exists: "error.code.codex_account_exists",
  codex_recipe_unsupported: "error.code.codex_recipe_unsupported",
  commit_message_empty: "error.code.commit_message_empty",
  commit_review_changed: "error.code.commit_review_changed",
  commit_undo_branch_moved: "error.code.commit_undo_branch_moved",
  commit_undo_detached: "error.code.commit_undo_detached",
  commit_undo_unavailable: "error.code.commit_undo_unavailable",
  compaction_unavailable: "error.code.compaction_unavailable",
  conversation_lookup_failed: "error.code.conversation_lookup_failed",
  conversation_lookup_needs_agent: "error.code.conversation_lookup_needs_agent",
  conversation_lookup_refused: "error.code.conversation_lookup_refused",
  conversation_reference_refused: "error.code.conversation_reference_refused",
  custom_recipe_disabled: "error.code.custom_recipe_disabled",
  directory_junction_failed: "error.code.directory_junction_failed",
  directory_junction_requires_windows: "error.code.directory_junction_requires_windows",
  draft_agent_failed: "error.code.draft_agent_failed",
  draft_agent_result_missing: "error.code.draft_agent_result_missing",
  draft_agent_stdin_unavailable: "error.code.draft_agent_stdin_unavailable",
  draft_agent_timed_out: "error.code.draft_agent_timed_out",
  folder_exists: "error.code.folder_exists",
  folder_missing: "error.code.folder_missing",
  git_missing: "error.code.git_missing",
  git_changes_refresh_failed: "error.code.git_changes_refresh_failed",
  git_ref_starts_with_dash: "error.code.git_ref_starts_with_dash",
  host_already_exists: "error.code.host_already_exists",
  host_busy: "error.code.host_busy",
  host_in_use: "error.code.host_in_use",
  host_unreachable: "error.code.host_unreachable",
  host_work_folder_in_use: "error.code.host_work_folder_in_use",
  image_too_large: "error.code.image_too_large",
  invalid_base_upstream: "error.code.invalid_base_upstream",
  invalid_conversation_response: "error.code.invalid_conversation_response",
  invalid_draft_agent_json: "error.code.invalid_draft_agent_json",
  invalid_git_url: "error.code.invalid_git_url",
  invalid_host_target: "error.code.invalid_host_target",
  ssh_endpoint_invalid: "error.code.ssh_endpoint_invalid",
  invalid_host_work_folder: "error.code.invalid_host_work_folder",
  invalid_project_name: "error.code.invalid_project_name",
  invalid_recipe_agent_json: "error.code.invalid_recipe_agent_json",
  invalid_terminal_worker_task: "error.code.invalid_terminal_worker_task",
  invalid_ticket_pattern: "error.code.invalid_ticket_pattern",
  launch_arg_refused: "error.code.launch_arg_refused",
  ledger_not_configured: "error.code.ledger_not_configured",
  ledger_path_outside_project: "error.code.ledger_path_outside_project",
  linked_destination_outside_worktree: "error.code.linked_destination_outside_worktree",
  linked_path_contains_worktree: "error.code.linked_path_contains_worktree",
  linked_source_outside_repo: "error.code.linked_source_outside_repo",
  local_branch_differs: "error.code.local_branch_differs",
  local_host_always_on: "error.code.local_host_always_on",
  local_host_has_no_work_folder: "error.code.local_host_has_no_work_folder",
  local_host_required: "error.code.local_host_required",
  local_host_uses_local_repo: "error.code.local_host_uses_local_repo",
  local_project_root_missing: "error.code.local_project_root_missing",
  local_repository_missing: "error.code.local_repository_missing",
  local_worktree_required: "error.code.local_worktree_required",
  model_controls_unavailable: "error.code.model_controls_unavailable",
  not_git_repository: "error.code.not_git_repository",
  not_multi_git_repository: "error.code.not_multi_git_repository",
  not_signed_in: "error.code.not_signed_in",
  not_single_git_repository: "error.code.not_single_git_repository",
  open_folder_failed: "error.code.open_folder_failed",
  open_in_launch_failed: "error.code.open_in_launch_failed",
  open_in_program_missing: "error.code.open_in_program_missing",
  path_missing: "error.code.path_missing",
  path_not_file: "error.code.path_not_file",
  path_not_folder: "error.code.path_not_folder",
  path_outside_worktree: "error.code.path_outside_worktree",
  project_add_empty: "error.code.project_add_empty",
  project_config_invalid: "error.code.project_config_invalid",
  project_name_required: "error.code.project_name_required",
  project_name_taken: "error.code.project_name_taken",
  project_repository_changed: "error.code.project_repository_changed",
  pty_already_alive: "error.code.pty_already_alive",
  pty_exited: "error.code.pty_exited",
  pty_input_failed: "error.code.pty_input_failed",
  pty_input_stalled: "error.code.pty_input_stalled",
  pty_not_attached: "error.code.pty_not_attached",
  input_refused_prompt: "m33.inputRefused",
  host_unavailable: "error.code.host_unavailable",
  host_protocol_newer: "error.code.host_protocol_newer",
  host_replaced: "error.code.host_replaced",
  pty_not_found: "error.code.pty_not_found",
  pty_start_cancelled: "error.code.pty_start_cancelled",
  reauth_other_account: "error.code.reauth_other_account",
  recipe_agent_empty_result: "error.code.recipe_agent_empty_result",
  recipe_agent_failed: "error.code.recipe_agent_failed",
  recipe_agent_job_failed: "error.code.recipe_agent_job_failed",
  recipe_agent_missing: "error.code.recipe_agent_missing",
  recipe_agent_result_missing: "error.code.recipe_agent_result_missing",
  recipe_agent_stdin_unavailable: "error.code.recipe_agent_stdin_unavailable",
  recipe_agent_timed_out: "error.code.recipe_agent_timed_out",
  remote_commit_uncertain: "error.code.remote_commit_uncertain",
  remote_commit_undo_uncertain: "error.code.remote_commit_undo_uncertain",
  remote_git_operation_refused: "error.code.remote_git_operation_refused",
  remote_index_write_uncertain: "error.code.remote_index_write_uncertain",
  remote_host_preflight_failed: "error.code.remote_host_preflight_failed",
  remote_repository_invalid: "error.code.remote_repository_invalid",
  remote_repository_path_missing: "error.code.remote_repository_path_missing",
  remote_repository_required: "error.code.remote_repository_required",
  remote_terminal_refused: "error.code.remote_terminal_refused",
  remote_terminal_startup_unavailable: "error.code.remote_terminal_startup_unavailable",
  remote_tmux_terminal_missing: "error.code.remote_tmux_terminal_missing",
  repository_already_added: "error.code.repository_already_added",
  repository_location_taken: "error.code.repository_location_taken",
  repository_in_use: "error.code.repository_in_use",
  last_repository: "error.code.last_repository",
  last_location: "error.code.last_location",
  project_folder_only: "error.code.project_folder_only",
  session_busy: "error.code.session_busy",
  session_changed_during_deletion: "error.code.session_changed_during_deletion",
  session_is_not_team_lead: "error.code.session_is_not_team_lead",
  session_mode_unavailable: "error.code.session_mode_unavailable",
  session_model_controls_unavailable: "error.code.session_model_controls_unavailable",
  session_worktree_missing: "error.code.session_worktree_missing",
  source_control_ai_disabled: "error.code.source_control_ai_disabled",
  ssh_key_cleanup_failed: "error.code.ssh_key_cleanup_failed",
  ssh_key_exists: "error.code.ssh_key_exists",
  ssh_key_refusal_cleanup_failed: "error.code.ssh_key_refusal_cleanup_failed",
  ssh_key_refused: "error.code.ssh_key_refused",
  team_lead_missing: "error.code.team_lead_missing",
  team_service_unavailable: "error.code.team_service_unavailable",
  terminal_already_attached: "error.code.terminal_already_attached",
  terminal_limit: "error.code.terminal_limit",
  terminal_worker_not_running: "error.code.terminal_worker_not_running",
  ticket_missing: "error.code.ticket_missing",
  unknown_host_kind: "error.code.unknown_host_kind",
  unknown_open_in: "error.code.unknown_open_in",
  unknown_project_color: "error.code.unknown_project_color",
  unknown_project_kind: "error.code.unknown_project_kind",
  unknown_transcript_read_only: "error.code.unknown_transcript_read_only",
  vs_code_cli_missing: "error.code.vs_code_cli_missing",
  vs_code_launch_failed: "error.code.vs_code_launch_failed",
  vs_code_no_exit_code: "error.code.vs_code_no_exit_code",
  vs_code_open_failed: "error.code.vs_code_open_failed",
  vs_code_remote_open_failed: "error.code.vs_code_remote_open_failed",
  worker_bypass_refused: "error.code.worker_bypass_refused",
  worktree_commits_on_no_branch: "error.code.worktree_commits_on_no_branch",
  worktree_dirty: "error.code.worktree_dirty",
  worktree_has_local_files: "error.code.worktree_has_local_files",
  worktree_cleanup_pending: "error.code.worktree_cleanup_pending",
  worktree_root_not_absolute: "error.code.worktree_root_not_absolute",
  worktree_script_failed: "error.code.worktree_script_failed",
  worktree_script_unavailable: "error.code.worktree_script_unavailable",
  wsl_changes_host_not_running: "error.code.wsl_changes_host_not_running",
  wsl_files_host_not_running: "error.code.wsl_files_host_not_running",
  ssh_files_unsupported: "error.code.ssh_files_unsupported",
  watchdog_local_unsupported: "error.code.watchdog_local_unsupported",
  watchdog_processes_changed: "error.code.watchdog_processes_changed",
  storage_space: "error.code.storage_space",
  image_refused: "error.code.image_refused",
  image_missing: "error.code.image_missing",
};

function message(e: unknown): string {
  if (typeof e === "object" && e !== null && "message" in e && typeof e.message === "string") return e.message;
  try {
    return String(e);
  } catch {
    return "";
  }
}

function isErrorCode(code: string): code is ErrorCode {
  return Object.hasOwn(TITLES, code);
}

export function isTerminalHostForeignLogon(e: unknown): boolean {
  return message(e) === "[host_unavailable] foreign_logon";
}

export function describeError(e: unknown): DescribedError {
  if (isDbError(e)) return { code: null, title: t(dbErrorTitleKey(e.kind)), detail: e.message };
  if (isTerminalHostForeignLogon(e)) return { code: "host_unavailable", title: t("m34.foreignLogon"), detail: "" };

  const detail = message(e);
  const prefix = /^\[([a-z][a-z0-9_]*)\] /.exec(detail);
  if (prefix?.[1] && isErrorCode(prefix[1])) {
    return { code: prefix[1], title: t(TITLES[prefix[1]]), detail: detail.slice(prefix[0].length) };
  }

  // Legacy CoreError display strings retain their prefix as part of the diagnostic.
  const legacy = prefix ? detail.slice(prefix[0].length) : detail;
  const kind = /^(io|database|git|not found|conflict|invalid|process|timeout|internal): /i.exec(legacy)?.[1];
  const code = legacy === "remote command deadline exceeded" ? "timeout" : kind?.toLowerCase().replace(" ", "_");
  if (code && isErrorCode(code)) return { code, title: t(TITLES[code]), detail };
  return { code: null, title: t(TITLES.internal), detail };
}

const genericCodes = new Set<ErrorCode>(["io", "database", "git", "not_found", "conflict", "invalid", "process", "timeout", "internal"]);

export function withErrorTitle(error: DescribedError, title?: string): DescribedError {
  return title !== undefined && (error.code === null || genericCodes.has(error.code)) ? { ...error, title } : error;
}

export function errorText(e: unknown): string {
  return describeError(e).title;
}

export function archiveErrorText(error: ArchiveError): string {
  switch (error.kind) {
    case "exit_code": return t("m33.archiveExit", { code: error.code });
    case "no_exit_code": return t("m33.archiveNoExitCode");
    case "timed_out": return t("m33.archiveTimeout");
    case "unavailable": return t("m33.archiveUnavailable");
    case "unreadable": return t("m33.archiveUnreadable");
    case "interrupted": return t("m33.archiveInterrupted");
  }
}
