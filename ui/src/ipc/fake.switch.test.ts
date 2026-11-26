import { expect, it, vi } from "vitest";
import type { HandoffLabels } from "../bindings/HandoffLabels";
import type { SwitchTarget } from "../bindings/SwitchTarget";
import { FakeApi } from "./fake";
import { TauriApi } from "./tauri";

const labels: HandoffLabels = {
  original_request: "Yêu cầu gốc",
  done_by: "Đã làm ({agent})",
  changes: "Thay đổi",
  next_step: "Việc tiếp theo",
  since_other: "Trong lúc đó {agent} đã làm",
  ran: "Đã chạy {n} lệnh, sửa {m} file",
  uncommitted: "Chưa commit: {staged} đã stage, {changed} đã sửa, {untracked} chưa theo dõi",
};
const codex: SwitchTarget = { agent: "codex", account_id: null };
const claude: SwitchTarget = { agent: "claude", account_id: null };

// S-SW-4, S-SW-6
it("fake_handoff_preview: a brief from the transcript and the mode line, with nothing changed", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-a1"]!.push({ seq: 99, at: "t", event: { type: "user_message", text: "Mở PR giúp mình\nnhánh fix/don-hang", attachments: [], steered: false } });
  api.sessions.find(s => s.id === "s-a1")!.permission_mode = "bypass";
  const before = structuredClone(api.seed);
  const preview = await api.handoffPreview("s-a1", codex, labels);
  const brief = "## Yêu cầu gốc\nĐơn hàng bị tạo hai lần khi bấm Lưu liên tiếp. Sửa giúp mình.\n\n## Việc tiếp theo\n> Mở PR giúp mình\n> nhánh fix/don-hang";
  expect(preview).toEqual({
    target: codex, account_label: null, resume: false, brief, est_tokens: Math.ceil([...brief].length / 4), truncated: false,
    mode_from: "bypass", mode_to: "ask", mode_changed: true, blocked: null, old_agent_limited: false,
  });
  expect(api.seed).toEqual(before);
  expect(api.calls.at(-1)).toEqual({ name: "handoffPreview", args: ["s-a1", codex, labels] });
});

// S-SW-3, S-SW-10
it("fake_handoff_preview: the refusals in the core's order, and Plan first only on Claude", async () => {
  const api = new FakeApi();
  const blocked = async (id: string, target = codex) => (await api.handoffPreview(id, target, labels)).blocked;
  expect(await blocked("s-run")).toBe("working");
  expect(await blocked("s-perm")).toBe("ask_open");
  expect(await blocked("s-start")).toBe("starting");
  expect(await blocked("s-sleep", claude)).toBe("terminal_session");
  api.sessions.find(s => s.id === "s-a2")!.team = { role: "lead" };
  expect(await blocked("s-a2")).toBe("team_member");
  expect(await blocked("s-a1", claude)).toBe("same_conversation");
  api.health = { ...api.health, codex: null };
  expect(await blocked("s-a1")).toBe("not_installed");
  api.health = { ...api.health, codex: "codex-cli 0.5.0" };
  api.seed.auth["codex|"] = { state: "logged_out", method: null, email: null, plan: null };
  expect(await blocked("s-a1")).toBe("not_signed_in");
  expect(await blocked("s-wait", claude)).toBe("same_conversation");
  api.sessions.find(s => s.id === "s-a3")!.permission_mode = "plan";
  const toCodex = await api.handoffPreview("s-a3", codex, labels);
  expect([toCodex.mode_from, toCodex.mode_to, toCodex.mode_changed]).toEqual(["plan", "ask", true]);
  await expect(api.handoffPreview("nope", codex, labels)).rejects.toThrow();
});

// S-SW-4
it("tauri asks the core for the preview with the session, the target and the labels", async () => {
  const shown = { target: codex, account_label: null, resume: false, brief: "", est_tokens: 0, truncated: false, mode_from: "ask", mode_to: "ask", mode_changed: false, blocked: null, old_agent_limited: false };
  const invoke = vi.fn().mockResolvedValueOnce(shown);
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  expect(await new TauriApi().handoffPreview("s1", codex, labels)).toEqual(shown);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("handoff_preview", { id: "s1", target: codex, labels }, undefined);
  vi.unstubAllGlobals();
});
