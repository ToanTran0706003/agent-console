import { expect, test } from "vitest";
import { agentError, noticeText } from "./group";
import { setLanguage, t } from "../../i18n";

// S-CX-2
test.each([
  ["vi", "Đã nén ngữ cảnh"],
  ["en", "Context compacted"],
] as const)("the Codex compaction notice is translated in %s", (language, expected) => {
  setLanguage(language);
  expect(noticeText("notice.codex_context_compacted", t)).toBe(expected);
});

test("notice and agent errors split only the first pipe", () => {
  for (const [lang, expected] of [["vi", "Không khởi chạy được w3|detail"], ["en", "Could not start w3|detail"]] as const) {
    setLanguage(lang);
    expect(noticeText("notice.team_worker_start_failed|w3|detail", t)).toBe(expected);
    expect(agentError("notice.team_worker_start_failed|w3|detail", t)).toEqual({ title: expected, detail: null });
    expect(noticeText("notice.team_app_closed", t)).toBe(t("notice.team_app_closed"));
    expect(noticeText("notice.unknown", t)).toBe("notice.unknown");
    expect(noticeText("notice.unknown|w3", t)).toBe("notice.unknown|w3");
    expect(agentError("notice.unknown|w3", t)).toEqual({ title: "notice.unknown|w3", detail: null });
    expect(noticeText("raw|text", t)).toBe("raw|text");
    expect(agentError(" raw|text ", t)).toEqual({ title: t("error.agent"), detail: "raw|text" });
  }
});

test("team terminal notices translate in both languages", () => {
  for (const lang of ["vi", "en"] as const) {
    setLanguage(lang);
    for (const key of ["notice.team_trust", "notice.team_open_terminal", "notice.team_codex_own_server"]) {
      expect(noticeText(key, t)).toBe(t(key));
      expect(t(key)).not.toBe(key);
    }
  }
});

test("team MCP agent errors translate in both languages", () => {
  for (const lang of ["vi", "en"] as const) {
    setLanguage(lang);
    for (const key of ["notice.team_mcp_name_taken", "notice.team_mcp_unreadable"]) {
      expect(agentError(key, t)).toEqual({ title: t(key), detail: null });
      expect(t(key)).not.toBe(key);
    }
  }
});

// M10-T27 review (S3): a terminal start that is refused for the characters of its arguments says so in the transcript
test("a refused launch translates in both languages", () => {
  for (const lang of ["vi", "en"] as const) {
    setLanguage(lang);
    expect(agentError("notice.launch_arg_refused", t)).toEqual({ title: t("notice.launch_arg_refused"), detail: null });
    expect(t("notice.launch_arg_refused")).not.toBe("notice.launch_arg_refused");
  }
});
