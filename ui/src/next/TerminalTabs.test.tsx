import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { Terminal } from "@xterm/xterm";
import { expect, it, vi } from "vitest";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

it("shows the unsupported host reason without launching a shell in that strip", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Shell" });
  const shells = vi.spyOn(api, "terminalAvailableShells");
  const open = vi.spyOn(api, "tabsOpen");
  const trigger = screen.getByRole("button", { name: "New tab" });
  await user.click(trigger);
  const menu = screen.getByRole("menu", { name: "New tab" });
  const terminal = within(menu).getByRole("menuitem", { name: /^New terminal/ });
  expect(terminal).toBeDisabled();
  expect(terminal).toHaveTextContent("Extra shells require a local or WSL session.");
  expect(within(menu).getByRole("menuitem", { name: "New Claude session" })).toHaveFocus();
  await user.click(terminal);
  expect(shells).not.toHaveBeenCalled();
  expect(open).not.toHaveBeenCalled();
  await user.keyboard("{Escape}");
  expect(trigger).toHaveFocus();
});

it("keeps three independent SSH owners through splits, moves and transport loss without replay", async () => {
  const api = previewFake("three-terminals");
  api.seed.settings.language = "en";
  const inputs = vi.spyOn(Terminal.prototype, "onData");
  const open = vi.spyOn(api, "ptyOpen");
  const write = vi.spyOn(api, "ptyWrite");
  const { user, unmount } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Shell" });
  await user.click(screen.getByRole("button", { name: "Pane actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Split right" }));
  await user.click(screen.getAllByRole("button", { name: "Pane actions" })[0]!);
  await user.click(screen.getByRole("menuitem", { name: "Split down" }));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(3));
  const ids = open.mock.calls.map(call => call[0]);
  expect(new Set(ids).size).toBe(3);
  const sessions = ids.map(id => api.seed.sessions.find(s => s.id === id)!);
  expect(sessions.map(s => s.agent).sort()).toEqual(["blank", "claude", "codex"]);
  expect(new Set(sessions.map(s => s.host_id))).toEqual(new Set(["ssh:build-box"]));
  for (const [i, s] of sessions.entries()) {
    const pane = screen.getByRole("tab", { name: s.title }).closest("section")!;
    fireEvent.pointerDown(within(pane).getByRole("tabpanel"));
    act(() => inputs.mock.calls[(i + 1) % sessions.length]![0]("background"));
    expect(write).not.toHaveBeenCalledWith(expect.anything(), "background");
    act(() => inputs.mock.calls[i]![0]("key-" + i));
    await waitFor(() => expect(write).toHaveBeenCalledWith(s.id, "key-" + i));
  }
  fireEvent.keyDown(screen.getAllByRole("separator")[0]!, { key: "ArrowRight" });
  expect(open).toHaveBeenCalledTimes(3);
  const created = api.calls.filter(c => c.name === "sessionCreate").length;
  expect(created).toBe(3);
  act(() => sessions.forEach((s, i) => {
    api.ptyExit(s.id, 255);
    s.state = "disconnected";
    s.reconnect = i ? null : { attempt: 1, next_in_s: 30 };
    api.emit("session-changed", structuredClone(s));
  }));
  await user.click(await screen.findByRole("button", { name: "Stop retrying" }));
  await waitFor(() => expect(api.calls.some(c => c.name === "sessionReconnectStop")).toBe(true));
  for (const s of sessions) {
    const pane = screen.getByRole("tab", { name: s.title }).closest("section")!;
    await user.click(within(pane).getByRole("button", { name: "Reconnect" }));
  }
  await waitFor(() => expect(open).toHaveBeenCalledTimes(6));
  expect(open.mock.calls.slice(3).map(c => c[0]).sort()).toEqual(ids.sort());
  expect(open.mock.calls.every(c => !c[4])).toBe(true);
  expect(write).toHaveBeenCalledTimes(3);
  expect(api.calls.filter(c => c.name === "sessionCreate")).toHaveLength(created);
  fireEvent.contextMenu(screen.getByRole("tab", { name: "Shell" }));
  await user.click(screen.getByRole("menuitem", { name: "Move tab to next pane" }));
  expect(open).toHaveBeenCalledTimes(6);
  unmount();
  await waitFor(() => expect(api.calls.filter(c => c.name === "ptyDetach").length).toBeGreaterThanOrEqual(3));
});
