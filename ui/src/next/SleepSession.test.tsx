import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, test } from "vitest";
import { previewFake } from "../ipc/preview";
import { renderWithApi } from "../test/render";
import App from "./App";

test.each(["codex", "claude"] as const)("sleeps an idle %s chat from its session menu", async agent => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  const session = api.seed.sessions.find(s => s.id === "s-wait")!;
  Object.assign(session, { agent, mode: "chat", host_id: "local", state: "waiting_input" });
  await api.tabsOpen({ kind: "session", session_id: session.id, target: null });
  const { user } = renderWithApi(<App />, api);
  const row = await screen.findByRole("button", { name: session.title });
  fireEvent.contextMenu(row);
  await user.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Sleep" }));
  await waitFor(() => expect(api.calls.filter(call => call.name === "sessionSleep").map(call => call.args)).toEqual([[session.id]]));
  expect(row).toHaveAttribute("title", `${session.title} · Sleeping`);
  expect(within(row).getByText("Sleeping")).toBeVisible();
  await user.hover(screen.getByRole("tab", { name: session.title }));
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Sleeping");
  await user.click(screen.getByRole("button", { name: "Sessions board" }));
  const card = screen.getAllByRole("group").find(node => node.dataset.sessionId === session.id)!;
  expect(within(card).getByText("Sleeping")).toBeVisible();
});

test("sleeping a running chat confirms first and cancel preserves the turn", async () => {
  const api = previewFake("workspaces");
  api.seed.settings.language = "en";
  api.seed.settings.general.confirm_close_running = true;
  const session = api.seed.sessions.find(s => s.id === "s-wait")!;
  session.state = "working";
  const { user } = renderWithApi(<App />, api);
  const row = await screen.findByRole("button", { name: session.title });
  async function chooseSleep() {
    fireEvent.contextMenu(row);
    await user.click(within(screen.getByRole("menu")).getByRole("menuitem", { name: "Sleep" }));
  }
  await chooseSleep();
  const dialog = screen.getByRole("dialog", { name: "Stop the running agent?" });
  expect(within(dialog).getByRole("button", { name: "Cancel" })).toHaveFocus();
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(api.calls.filter(call => call.name === "sessionSleep")).toEqual([]);
  await chooseSleep();
  await user.click(screen.getByRole("button", { name: "Stop and sleep" }));
  await waitFor(() => expect(api.calls.filter(call => call.name === "sessionSleep").map(call => call.args)).toEqual([[session.id]]));
});
