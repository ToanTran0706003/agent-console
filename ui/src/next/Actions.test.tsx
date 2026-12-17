import { fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../test/render";
import { previewFake } from "../ipc/preview";
import { useUi } from "../state/ui";
import App from "./App";

it("honors remaps, terminal capture, IME and empty history", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.shortcuts.bindings.palette = ["Ctrl+J"];
  api.seed.settings.shortcuts.terminal_policy = "terminal_first";
  const { user } = renderWithApi(<App />, api);
  const main = await screen.findByRole("main");
  fireEvent.keyDown(main, { key: "j", ctrlKey: true, isComposing: true });
  main.classList.add("term-host");
  fireEvent.keyDown(main, { key: "j", ctrlKey: true });
  main.classList.remove("term-host");
  await user.keyboard("{Control>}k{/Control}");
  expect(screen.queryByRole("dialog")).toBeNull();
  await user.keyboard("{Control>}j{/Control}");
  expect(screen.queryByRole("group", { name: "Recent" })).toBeNull();
  expect(screen.getByRole("option", { name: /^Back\b/ })).toHaveAttribute("aria-disabled", "true");
  await user.keyboard("split right{Enter}");
  expect(screen.getByRole("dialog")).toBeVisible();
  expect(screen.getByRole("option")).toHaveTextContent("Unavailable");
});

it("invokes split once from the palette and renames the selected session once through F2", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  const update = vi.spyOn(api, "sessionUpdate");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab");
  await user.click(screen.getByRole("button", { name: "Search" }));
  await user.keyboard("split right{Enter}");
  expect(screen.getAllByRole("tablist")).toHaveLength(2);
  await user.click(screen.getByRole("tab"));
  await user.keyboard("{F2}");
  const input = screen.getByRole("textbox", { name: "Rename session" });
  await user.clear(input);
  await user.type(input, "Renamed{Enter}");
  await waitFor(() => expect(update).toHaveBeenCalledTimes(1));
  expect(update).toHaveBeenCalledWith("s-a2", { title: "Renamed" });
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  await screen.findByRole("tab", { name: "Renamed" });
});

it("uses the saved tab slots, reopens once and shares history with the buttons", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.shortcuts.bindings["tab-cycle"] = ["Ctrl+J", "Ctrl+L"];
  api.seed.settings.shortcuts.bindings["nav-back"] = ["Alt+ArrowLeft"];
  for (const id of ["s-a1", "s-a2"]) await api.tabsOpen({ kind: "session", session_id: id, target: null });
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab", { name: "Báo cáo doanh thu" });
  await user.keyboard("{Control>}l{/Control}");
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
  expect(useUi.getState().currentSessionId).toBe("s-a2");
  await user.click(screen.getByRole("button", { name: "Forward" }));
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  await user.click(screen.getByRole("button", { name: "Close Sửa lỗi đơn hàng" }));
  expect(screen.getAllByRole("tab")).toHaveLength(1);
  await user.keyboard("{Control>}{Shift>}t{/Shift}{/Control}");
  await screen.findByRole("tab", { name: "Sửa lỗi đơn hàng" });
  expect(screen.getAllByRole("tab")).toHaveLength(2);
});

it("keeps terminal commands unavailable and runs an agent prompt exactly once", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.quick_commands.items = [
    { id: "a", label: "Agent example", action: "agent_prompt", agent: "codex", command: "", prompt: "Sample", append_enter: false, scope: { type: "global" } },
    { id: "t", label: "Shell example", action: "terminal_command", agent: "codex", command: "example", prompt: "", append_enter: false, scope: { type: "global" } },
  ];
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  const send = vi.spyOn(api, "sessionSend");
  const write = vi.spyOn(api, "ptyWrite");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab");
  await user.keyboard("{Control>}k{/Control}shell example{Enter}");
  expect(screen.getByRole("option")).toHaveTextContent("This view is not available yet");
  expect(write).not.toHaveBeenCalled();
  await user.clear(screen.getByRole("combobox"));
  await user.keyboard("agent example");
  await user.click(screen.getByRole("option"));
  await waitFor(() => expect(send).toHaveBeenCalledTimes(1));
  expect(send).toHaveBeenCalledWith(expect.any(String), "Sample", [], false);
});

it("reloads keybindings once and surfaces invalid entries", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  const path = vi.spyOn(api, "keybindingsPath");
  const reload = vi.spyOn(api, "keybindingsReload").mockResolvedValue({ applied: 2, invalid: [{ action: "bad", binding: "?", reason: "invalid" }] });
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("main");
  await user.keyboard("{Control>}k{/Control}reload{Enter}");
  expect(path).toHaveBeenCalledTimes(1);
  expect(reload).toHaveBeenCalledTimes(1);
  await screen.findByText(/2 applied, 1 not applied/);
});

it("routes tab context menu, keyboard menu and palette through the same focused pane actions", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  for (const id of ["s-a1", "s-a2"]) await api.tabsOpen({ kind: "session", session_id: id, target: null });
  const { user } = renderWithApi(<App />, api);
  const tab = await screen.findByRole("tab", { name: "Sửa lỗi đơn hàng" });
  fireEvent.contextMenu(tab);
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  expect(screen.queryByRole("menuitem", { name: "Split right" })).toBeNull();
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Pane actions" }));
  await user.click(screen.getByRole("menuitem", { name: "Split right" }));
  expect(screen.getAllByRole("tablist")).toHaveLength(2);
  expect(screen.queryByRole("menu")).toBeNull();
  await user.keyboard("{Shift>}{F10}{/Shift}");
  expect(screen.getByRole("menuitem", { name: "Rename session" })).toHaveTextContent("F2");
  await user.keyboard("{Escape}");
  expect(screen.getByRole("tab", { name: "Sửa lỗi đơn hàng" })).toHaveFocus();
  await user.keyboard("{Control>}k{/Control}move tab to next pane{Enter}");
  expect(screen.getAllByRole("tablist")).toHaveLength(1);
  expect(screen.getAllByRole("tab")).toHaveLength(2);
});

it("hides unavailable screens and UI switches without converting the session", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  const update = vi.spyOn(api, "sessionUpdate");
  const launch = vi.spyOn(api, "sessionCreate");
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab");
  await user.keyboard("{Control>}k{/Control}session form");
  expect(screen.queryByRole("option")).toBeNull();
  for (const query of ["old ui", "new ui", "open database", "go to file"]) {
    await user.clear(screen.getByRole("combobox"));
    await user.keyboard(query);
    expect(screen.queryByRole("option")).toBeNull();
  }
  await user.keyboard("{Enter}{Escape}{Control>}{Shift>}j{/Shift}{/Control}");
  expect(update).not.toHaveBeenCalled();
  expect(launch).not.toHaveBeenCalled();
});

it("prevents duplicate rename while a save is pending and retries after failure", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  await api.tabsOpen({ kind: "session", session_id: "s-a2", target: null });
  let fail!: (error: Error) => void;
  const update = vi.spyOn(api, "sessionUpdate").mockImplementationOnce(() => new Promise((_, reject) => { fail = reject; }));
  const { user } = renderWithApi(<App />, api);
  await screen.findByRole("tab");
  await user.keyboard("{F2}Sample{Enter}{Enter}");
  expect(update).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
  fail(new Error("offline"));
  await screen.findByRole("alert");
  await user.click(screen.getByRole("button", { name: "Save" }));
  await screen.findByRole("tab", { name: "Sample" });
  expect(update).toHaveBeenCalledTimes(2);
});
