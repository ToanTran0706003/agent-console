import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { Session } from "../../bindings/Session";
import type { SessionPeek } from "../../bindings/SessionPeek";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { GridPane } from "./GridPane";

function pane(hosted: boolean, host_id = "local", agent: Session["agent"] = "codex") {
  const api = new FakeApi();
  const session: Session = { ...api.sessions.find(s => s.id === "s-sleep")!, state: "waiting_input", host_id, agent,
    team: { role: "worker", lead_id: "lead" } };
  const onOpen = vi.fn();
  const onAnswer = vi.fn();
  const grid = (peek?: SessionPeek) => <GridPane session={session} peek={peek} selected hosted={hosted}
    onOpen={onOpen} onSelect={vi.fn()} onAnswer={onAnswer} inputRef={null} />;
  const { user, rerender } = renderWithApi(grid(), api);
  return { user, onOpen, onAnswer, api, showPrompt: (peek: SessionPeek) => rerender(grid(peek)), box: screen.getByRole("textbox") };
}

test.each(["local", "ssh:remote", "wsl:guest"])("unhosted or remote %s keeps the draft and blocks both submit shortcuts", async host => {
  const { user, api, box, onOpen } = pane(host !== "local", host);
  await user.type(box, "yes{Enter}{Control>}{Enter}{/Control}");
  expect(box).toHaveValue("yes");
  expect(box).toHaveAttribute("aria-disabled", "true");
  expect(screen.getByText(/Không thể trả lời tại đây/)).toBeVisible();
  expect(api.calls.filter(c => ["ptyWrite", "terminalSendText", "sessionSend"].includes(c.name))).toEqual([]);
  await user.click(screen.getByRole("button", { name: "Mở terminal" }));
  expect(onOpen).toHaveBeenCalledOnce();
});

test.each([
  ["claude", "trust"], ["claude", "held permission"], ["codex", "permission"],
  ["codex", "question"], ["codex", "unknown input"],
] as const)("m38_grid_guard_keeps_prompt_and_draft_without_raw_write (%s %s)", async (agent, prompt) => {
  const { user, api, box, onOpen, onAnswer, showPrompt } = pane(true, "local", agent);
  let rejectSend!: (error: Error) => void;
  const send = vi.spyOn(api, "terminalSendText").mockImplementationOnce(() => new Promise((_, reject) => {
    rejectSend = reject;
  }));
  await user.type(box, "yes{Enter}{Control>}{Enter}{/Control}");
  expect(send).toHaveBeenCalledWith("s-sleep", "yes");

  // The latest provider state can arrive after the user pressed Enter and before the guarded send completes.
  const permission = prompt.includes("permission") ? {
    request_id: "request", tool: "Read", input_summary: prompt, risky: true, deadline: "2026-12-18T00:00:00Z",
  } : null;
  showPrompt({ session_id: "s-sleep", last_agent_text: prompt, pending_permission: permission, last_error: null,
    last_notice: null, last_turn_completed: null, terminal_tail: [] });
  await act(async () => rejectSend(new Error("[input_refused_prompt] refused")));
  expect(box).toHaveValue("yes");
  expect(screen.getByText(prompt)).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Mở terminal" }));
  expect(onOpen).toHaveBeenCalledOnce();
  expect(send).toHaveBeenCalledOnce();
  expect(onAnswer).not.toHaveBeenCalled();
  expect(api.calls.filter(c => ["ptyWrite", "sessionSend"].includes(c.name))).toEqual([]);
});

test("unhosted terminal recovery allows discard but cannot send again", async () => {
  const { api, user } = pane(false);
  api.deliveries = [{ seq: 4, retry: "retry", item: { id: "d", session_id: "s-sleep", state: "failed", error: null, request_id: null } }];
  api.emit("delivery-changed", { session_id: "s-sleep" });
  expect(await screen.findByRole("button", { name: "Gửi lại" })).toBeDisabled();
  await user.click(screen.getByRole("button", { name: "Bỏ" }));
  await user.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Bỏ" }));
  await waitFor(() => expect(screen.queryByText("Không gửi được")).toBeNull());
  expect(api.calls.some(c => c.name === "deliveryRetry")).toBe(false);
});
