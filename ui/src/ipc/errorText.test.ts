import { createElement } from "react";
import { screen } from "@testing-library/react";
import { expect, it, vi as mock } from "vitest";
import type { DbError } from "../bindings/DbError";
import type { ErrorCode } from "../bindings/ErrorCode";
import { en, setLanguage, vi } from "../i18n";
import { renderWithApi } from "../test/render";
import { ErrorState } from "../ui/ErrorState";
import { describeError, errorText } from "./errorText";

const codes = {
  io: true,
  database: true,
  git: true,
  not_found: true,
  conflict: true,
  invalid: true,
  process: true,
  timeout: true,
  internal: true,
  account_config_missing: true,
  account_config_parent_traversal: true,
  account_env_override: true,
  account_exists: true,
  account_folder_not_owned: true,
  account_label_empty: true,
  account_provider_mismatch: true,
  account_removing: true,
  account_signed_out: true,
  archive_failed: true,
  attachment_not_file: true,
  base_ref_missing: true,
  blank_session_has_no_agent: true,
  blank_terminal_cannot_lead: true,
  branch_checked_out: true,
  branch_exists: true,
  branch_prefix_invalid: true,
  branch_prefix_required: true,
  branch_prefix_unsafe_characters: true,
  claude_account_exists: true,
  cli_missing: true,
  codex_account_exists: true,
  codex_recipe_unsupported: true,
  commit_message_empty: true,
  commit_review_changed: true,
  commit_undo_branch_moved: true,
  commit_undo_detached: true,
  commit_undo_unavailable: true,
  compaction_unavailable: true,
  conversation_lookup_failed: true,
  conversation_lookup_needs_agent: true,
  conversation_lookup_refused: true,
  conversation_reference_refused: true,
  custom_recipe_disabled: true,
  directory_junction_failed: true,
  directory_junction_requires_windows: true,
  draft_agent_failed: true,
  draft_agent_result_missing: true,
  draft_agent_stdin_unavailable: true,
  draft_agent_timed_out: true,
  folder_exists: true,
  folder_missing: true,
  git_missing: true,
  git_changes_refresh_failed: true,
  git_ref_starts_with_dash: true,
  host_already_exists: true,
  host_busy: true,
  host_in_use: true,
  host_unreachable: true,
  host_work_folder_in_use: true,
  image_too_large: true,
  invalid_base_upstream: true,
  invalid_conversation_response: true,
  invalid_draft_agent_json: true,
  invalid_git_url: true,
  invalid_host_target: true,
  ssh_endpoint_invalid: true,
  invalid_host_work_folder: true,
  invalid_project_name: true,
  invalid_recipe_agent_json: true,
  invalid_terminal_worker_task: true,
  invalid_ticket_pattern: true,
  launch_arg_refused: true,
  ledger_not_configured: true,
  ledger_path_outside_project: true,
  linked_destination_outside_worktree: true,
  linked_path_contains_worktree: true,
  linked_source_outside_repo: true,
  local_branch_differs: true,
  local_host_always_on: true,
  local_host_has_no_work_folder: true,
  local_host_required: true,
  local_host_uses_local_repo: true,
  local_project_root_missing: true,
  local_repository_missing: true,
  local_worktree_required: true,
  model_controls_unavailable: true,
  not_git_repository: true,
  not_multi_git_repository: true,
  not_signed_in: true,
  not_single_git_repository: true,
  open_folder_failed: true,
  open_in_launch_failed: true,
  open_in_program_missing: true,
  path_missing: true,
  path_not_file: true,
  path_not_folder: true,
  path_outside_worktree: true,
  project_add_empty: true,
  project_config_invalid: true,
  project_name_required: true,
  project_name_taken: true,
  project_repository_changed: true,
  pty_already_alive: true,
  pty_exited: true,
  pty_input_failed: true,
  pty_input_stalled: true,
  pty_not_attached: true,
  input_refused_prompt: true,
  host_unavailable: true,
  host_protocol_newer: true,
  host_replaced: true,
  pty_not_found: true,
  pty_start_cancelled: true,
  reauth_other_account: true,
  recipe_agent_empty_result: true,
  recipe_agent_failed: true,
  recipe_agent_job_failed: true,
  recipe_agent_missing: true,
  recipe_agent_result_missing: true,
  recipe_agent_stdin_unavailable: true,
  recipe_agent_timed_out: true,
  remote_commit_uncertain: true,
  remote_commit_undo_uncertain: true,
  remote_git_operation_refused: true,
  remote_index_write_uncertain: true,
  remote_host_preflight_failed: true,
  remote_repository_invalid: true,
  remote_repository_path_missing: true,
  remote_repository_required: true,
  remote_terminal_refused: true,
  remote_terminal_startup_unavailable: true,
  remote_tmux_terminal_missing: true,
  repository_already_added: true,
  repository_location_taken: true,
  repository_in_use: true,
  last_repository: true,
  last_location: true,
  project_folder_only: true,
  session_busy: true,
  session_changed_during_deletion: true,
  session_is_not_team_lead: true,
  session_mode_unavailable: true,
  session_model_controls_unavailable: true,
  session_worktree_missing: true,
  source_control_ai_disabled: true,
  ssh_key_cleanup_failed: true,
  ssh_key_exists: true,
  ssh_key_refusal_cleanup_failed: true,
  ssh_key_refused: true,
  team_lead_missing: true,
  team_service_unavailable: true,
  terminal_already_attached: true,
  terminal_limit: true,
  terminal_worker_not_running: true,
  ticket_missing: true,
  unknown_host_kind: true,
  unknown_open_in: true,
  unknown_project_color: true,
  unknown_project_kind: true,
  unknown_transcript_read_only: true,
  vs_code_cli_missing: true,
  vs_code_launch_failed: true,
  vs_code_no_exit_code: true,
  vs_code_open_failed: true,
  vs_code_remote_open_failed: true,
  worker_bypass_refused: true,
  worktree_commits_on_no_branch: true,
  worktree_dirty: true,
  worktree_has_local_files: true,
  worktree_cleanup_pending: true,
  worktree_root_not_absolute: true,
  worktree_script_failed: true,
  worktree_script_unavailable: true,
  wsl_changes_host_not_running: true,
  wsl_files_host_not_running: true,
  ssh_files_unsupported: true,
  watchdog_local_unsupported: true,
  watchdog_processes_changed: true,
  storage_space: true,
  image_refused: true,
  image_missing: true,
} satisfies Record<ErrorCode, true>;

// S-DB-1
// S-GL-13
it("describe_error_table", () => {
  setLanguage("vi");
  const db: DbError = { kind: "auth", message: "server text", sqlstate: "28P01", detail: null, hint: null, position: null, rejection: null };
  const cases = [
    ["[project_name_taken] duplicate", "project_name_taken", "Đã có dự án tên này", "duplicate"],
    ["[repository_location_taken] duplicate", "repository_location_taken", "Đã có repo đăng ký ở vị trí này", "duplicate"],
    ["[repository_in_use] worktree", "repository_in_use", "Repo đang được worktree hoặc tác vụ xoá sử dụng", "worktree"],
    ["[last_repository] only repo", "last_repository", "Không thể tháo repo cuối cùng khỏi dự án", "only repo"],
    ["[last_location] only copy", "last_location", "Repo phải còn ít nhất một vị trí", "only copy"],
    ["[project_folder_only] folder", "project_folder_only", "Dự án thư mục không thể chứa repo", "folder"],
    ["[ssh_files_unsupported] remote files", "ssh_files_unsupported", "Chưa hỗ trợ xem tệp trên máy chủ SSH. Bạn vẫn có thể dùng terminal và Thay đổi.", "remote files"],
    ["io: failed to read", "io", "Không đọc hoặc ghi được tệp", "io: failed to read"],
    [db, null, "Sai tên đăng nhập hoặc mật khẩu", "server text"],
    [{ message: "driver text" }, null, "Đã xảy ra lỗi", "driver text"],
    [new Error("plain error"), null, "Đã xảy ra lỗi", "plain error"],
    ["plain string", null, "Đã xảy ra lỗi", "plain string"],
    ["[future_code] unknown", null, "Đã xảy ra lỗi", "[future_code] unknown"],
    [null, null, "Đã xảy ra lỗi", "null"],
  ] as const;
  for (const [input, code, title, detail] of cases) {
    expect(describeError(input)).toEqual({ code, title, detail });
    expect(errorText(input)).toBe(title);
  }
});

// S-GL-13
it("uncoded_error_gets_kind_title", () => {
  setLanguage("en");
  expect(describeError("git: cannot lock ref")).toMatchObject({ code: "git", title: "Git operation failed" });
});

// S-GL-13
it("error_codes_have_vi_and_en", () => {
  for (const [language, dictionary] of [["vi", vi], ["en", en]] as const) {
    setLanguage(language);
    for (const code of Object.keys(codes)) {
      const title = dictionary[`error.code.${code}`];
      expect(title, `${language === "vi" ? "Vietnamese" : "English"} title for ${code}`).toBeTruthy();
      expect(describeError(`[${code}] diagnostic`)).toEqual({ code, title, detail: "diagnostic" });
    }
  }
});

// S-GL-13
it("copy_details_includes_code_and_detail", async () => {
  setLanguage("vi");
  const { user } = renderWithApi(createElement(ErrorState, {
    error: { code: "path_outside_worktree", title: "Đường dẫn nằm ngoài worktree", detail: "Outside worktree" },
  }));
  const copy = mock.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  await user.click(screen.getByRole("button", { name: "Sao chép chi tiết" }));
  expect(copy).toHaveBeenCalledWith("Đường dẫn nằm ngoài worktree\n\n[path_outside_worktree] Outside worktree");
});
