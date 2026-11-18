import { act, screen } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { useSettings } from "../../state/settings";
import { useSessions } from "../../state/sessions";
import { SleepConfirm } from "../sidebar/SleepConfirm";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { ChatHeader } from "./ChatHeader";

beforeEach(() => setLanguage("en"));

test("S-SE-10 closes confirmation when its session exits in the store", async () => {
  const session = mkSession({ id: "s-run", state: "working" });
  const { api, user } = renderWithApi(<ChatHeader session={session} />);
  act(() => useSessions.getState().upsert(session));
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  act(() => useSessions.getState().upsert({ ...session, state: "exited" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.some(c => c.name === "sessionWake")).toBe(false);
});

test("S-SE-10 confirmation keeps the session captured on opening", async () => {
  const { api, user, rerender } = renderWithApi(<ChatHeader session={mkSession({ id: "s-run", state: "working" })} />);
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  rerender(<ChatHeader session={mkSession({ id: "s-other", state: "working" })} />);
  await user.click(screen.getByRole("button", { name: "Stop and sleep" }));
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s-run"] });
  expect(api.calls.some(c => c.name === "sessionWake")).toBe(false);
});

test("S-SE-10 waiting_input sleeps without confirmation in header", async () => {
  const { api, user } = renderWithApi(<ChatHeader session={mkSession({ id: "s-run", state: "waiting_input" })} />);
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s-run"] });
});

test.each([1, 2])("S-SE-10 bulk confirmation pluralizes %s running agents", n => {
  renderWithApi(<SleepConfirm runningCount={n} onClose={() => {}} onConfirm={() => {}} />);
  expect(screen.getByRole("dialog")).toHaveTextContent(`This selection contains ${n} running ${n === 1 ? "agent." : "agents."}`);
});

// S-SE-10
test.each(["working", "needs_permission"] as const)("S-SE-10 header confirms Sleep for %s, Cancel and Escape do not stop it", async state => {
  const { api, user } = renderWithApi(<ChatHeader session={mkSession({ id: "s-run", state })} />);
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  expect(screen.getByRole("dialog")).toBeVisible();
  expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
  expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Cancel" }));
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.filter(c => c.name === "sessionSleep")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  await user.click(screen.getByRole("button", { name: "Stop and sleep" }));
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s-run"] });
});

// S-SE-10
test("S-SE-10 header sleeps directly with confirmation off", async () => {
  const { api, user } = renderWithApi(<ChatHeader session={mkSession({ id: "s-run", state: "working" })} />);
  const settings = await api.settingsGet();
  settings.general.confirm_close_running = false;
  act(() => useSettings.getState().set(settings));
  await user.click(screen.getByRole("button", { name: "Sleep" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls).toContainEqual({ name: "sessionSleep", args: ["s-run"] });
});
