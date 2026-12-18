import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../i18n";
import { FakeApi } from "../ipc/fake";
import { useHosts } from "../state/hosts";
import { useSessions } from "../state/sessions";
import { renderWithApi } from "../test/render";
import { Board, boardColumns } from "./Board";

beforeEach(() => setLanguage("en"));

async function setup() {
  const api = new FakeApi();
  api.seed.sessions = api.seed.sessions.filter(s => ["s-perm", "s-a2", "s-run", "s-sleep", "s-wait"].includes(s.id));
  const open = vi.fn();
  const view = renderWithApi(<Board open={open} start={vi.fn()} />, api);
  await act(async () => {
    await Promise.all([useSessions.getState().load(api), useHosts.getState().load(api)]);
  });
  return { ...view, open };
}

const cards = () => screen.getAllByRole("group").filter(node => node.dataset.sessionId);
const order = () => cards().map(card => card.dataset.sessionId);
const card = (id: string) => cards().find(node => node.dataset.sessionId === id)!;

// S-SV-5
test("board_orders_waiting_error_running_idle", async () => {
  await setup();
  expect(order()).toEqual(["s-perm", "s-wait", "s-a2", "s-run", "s-sleep"]);
});

test("board_headers_use_agent_identity_marks", async () => {
  await setup();
  expect(within(card("s-perm")).getByRole("img", { name: "Claude" })).toHaveAttribute("fill", "var(--claude)");
  expect(within(card("s-sleep")).getByRole("img", { name: "Codex" })).toHaveAttribute("fill", "var(--codex)");
});

// S-SV-5
test("shared_reply_names_its_target_and_sends_only_there", async () => {
  const { api, user } = await setup();
  const first = api.seed.sessions.find(s => s.id === "s-run")!;
  await user.click(card(first.id));
  const reply = screen.getByRole("textbox", { name: /Reply to.*Tối ưu truy vấn/ });
  await user.type(reply, "keep going{Enter}");
  expect(api.calls.filter(call => call.name === "sessionSend")).toEqual([
    { name: "sessionSend", args: [first.id, "keep going", [], false] },
  ]);
  await user.type(reply, "draft");
  await user.click(screen.getByRole("button", { name: "Ubuntu" }));
  expect(screen.getByRole("textbox", { name: /Select a session/ })).toBeDisabled();
  fireEvent.keyDown(screen.getByRole("textbox"), { key: "Enter" });
  expect(api.calls.filter(call => call.name === "sessionSend")).toHaveLength(1);
});

// S-SV-5
test("automatic_columns_use_grid_width_and_manual_overrides", async () => {
  expect([1280, 1920, 400].map(boardColumns)).toEqual([2, 4, 1]);
  const { user, container } = await setup();
  await user.click(screen.getByRole("button", { name: "3" }));
  expect(container.querySelector(".board-grid")).toHaveAttribute("data-columns", "3");
});

// S-SV-5
test("state_group_change_waits_for_an_empty_or_unfocused_reply", async () => {
  const { user } = await setup();
  await user.click(card("s-a2"));
  const reply = screen.getByRole("textbox");
  await user.type(reply, "draft");
  const previous = order();
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, state: "waiting_input", updated_at: new Date().toISOString() }));
  expect(order()).toEqual(previous);
  await user.clear(reply);
  expect(order()[0]).toBe("s-run");
});

// S-SV-5
test("machine_and_multiple_state_filters_intersect", async () => {
  const { user } = await setup();
  await user.click(screen.getByRole("button", { name: /Waiting 2/ }));
  await user.click(screen.getByRole("button", { name: /Error 1/ }));
  expect(order()).toEqual(["s-perm", "s-wait", "s-a2"]);
  await user.click(screen.getByRole("button", { name: "Ubuntu" }));
  expect(order()).toEqual(["s-wait"]);
  await user.click(screen.getByRole("button", { name: "All" }));
  expect(order()).toEqual(["s-perm", "s-wait", "s-a2"]);
});

// S-SV-5
test.each(["Allow", "Deny", "a", "d"])("permission %s answers the selected request once", async action => {
  const { api, user } = await setup();
  // A safe permission is answered on the board; risky requests open the session for review.
  const read = api.sessionPeek.bind(api);
  vi.spyOn(api, "sessionPeek").mockImplementation(async (id, lines) => {
    const peek = await read(id, lines);
    return { ...peek, pending_permission: peek.pending_permission && { ...peek.pending_permission, risky: false } };
  });
  // Read after the update, since setup already loaded the seed peek.
  act(() => api.emit("session-changed", api.seed.sessions.find(s => s.id === "s-perm")!));
  const permissionCard = card("s-perm");
  await waitFor(() => expect(within(permissionCard).getByRole("button", { name: "Allow" })).toBeVisible());
  expect(within(permissionCard).getByRole("button", { name: "Allow" })).toHaveClass("btn-default", "perm-allow");
  expect(within(permissionCard).getByRole("button", { name: "Deny" })).toHaveClass("btn-outline");
  await user.click(permissionCard);
  if (action.length === 1) {
    await user.keyboard(action.repeat(2));
  } else {
    const button = within(permissionCard).getByRole("button", { name: action });
    fireEvent.click(button);
    fireEvent.click(button);
  }
  const calls = api.calls.filter(call => call.name === "sessionPermission");
  expect(calls).toHaveLength(1);
  expect(calls[0]?.args.slice(0, 2)).toEqual(["s-perm", "req-1"]);
  expect(calls[0]?.args[2]).toMatchObject({ type: action === "Allow" || action === "a" ? "allow" : "deny" });
});

// S-SV-5
test("board_navigation_and_reply_keys_do_not_steal_typing", async () => {
  const { api, user, open } = await setup();
  await user.click(card("s-perm"));
  await user.keyboard("jjk");
  expect(card("s-wait")).toHaveAttribute("data-selected", "true");
  await user.keyboard("{Enter}/");
  expect(open).toHaveBeenCalledWith("s-wait");
  const reply = screen.getByRole("textbox");
  expect(reply).toHaveFocus();
  await user.keyboard("jkad/");
  expect(reply).toHaveValue("jkad/");
  expect(api.calls.filter(call => call.name === "sessionPermission")).toEqual([]);
  await user.keyboard("{Escape}j");
  expect(card("s-a2")).toHaveAttribute("data-selected", "true");
});

// S-SV-5
test("disconnected_card_names_its_target_but_disables_reply", async () => {
  const { api, user } = await setup();
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, state: "disconnected" }));
  await user.click(card("s-wait"));
  expect(card("s-wait")).toHaveAttribute("data-offline", "true");
  expect(within(card("s-wait")).getAllByText(/Disconnected/).length).toBeGreaterThan(0);
  expect(screen.getByRole("textbox", { name: /Reply to.*Ubuntu/ })).toBeDisabled();
  await user.keyboard("{Enter}");
  expect(api.calls.filter(call => call.name === "sessionSend")).toEqual([]);
});

// S-SV-5
test("fake_peek_caps_the_blank_shell_tail_and_keeps_its_default", async () => {
  const api = new FakeApi();
  const lines = Array.from({ length: 20 }, (_, i) => `line ${i + 1}`);
  api.seed.terminalTails = { "s-exit": lines };
  expect((await api.sessionPeek("s-exit", 10)).terminal_tail).toEqual(lines.slice(-10));
  expect((await api.sessionPeek("s-exit", 99)).terminal_tail).toEqual(lines.slice(-14));
  expect((await api.sessionPeek("s-exit")).terminal_tail).toEqual(lines.slice(-3));
});
