import { act, fireEvent, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { useHosts } from "../../state/hosts";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { useUnsent } from "../../state/unsent";
import { useTranscript } from "../../state/transcript";
import { renderWithApi } from "../../test/render";
import { Composer } from "../../next/Composer";
import composerCss from "./composer.css?raw";
import toolbarCss from "./toolbar.css?raw";

beforeEach(() => setLanguage("en"));
afterEach(() => vi.useRealTimers());
async function composer(id = "s-run") {
  const view = renderWithApi(<Composer sessionId={id} />);
  await act(async () => {
    await Promise.all([useHosts.getState().load(view.api), useSessions.getState().load(view.api)]);
    useSettings.getState().set(await view.api.settingsGet());
  });
  return view;
}

// S-CH-8, S-VI-9
test("key_hints_only_while_typing", async () => {
  const { container } = await composer();
  expect(container.querySelector(".composer > .cstate")).toBeNull();
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "next message" } });
  expect(container.querySelector(".composer > .cstate")).toHaveTextContent(/Enter/);
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, state: "waiting_input" }));
  expect(container.querySelector(".composer > .cstate")).toBeNull();
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-run"]!, state: "working" }));
  expect(container.querySelector(".composer > .cstate")).toHaveTextContent(/Enter/);
  fireEvent.change(screen.getByRole("textbox"), { target: { value: "" } });
  expect(container.querySelector(".composer > .cstate")).toBeNull();
});

// S-VI-5, S-CH-8
test("state_message_above_the_frame", async () => {
  const { container } = await composer("s-perm");
  expect(container.querySelector(".composer-status")).toHaveTextContent(/Answer the request above/);
  expect(container.querySelector(".composer > .cstate")).toBeNull();
});

// S-RS-13, S-VI-5
test("pending_send_actions_above_the_frame", async () => {
  const { container } = await composer("s-wait");
  act(() => {
    const draft = { text: "pending message", attachments: [] };
    useUnsent.getState().beginSend("s-wait", draft, false, null, "transcript");
    useUnsent.getState().markUncertain("s-wait", draft);
  });
  const line = container.querySelector(".composer-status")!;
  expect(line).toHaveTextContent("Send again");
  expect(line).toContainElement(screen.getByRole("button", { name: "Edit" }));
  expect(screen.getAllByRole("status")).toHaveLength(1);
});

// S-VI-5: the existing transcript supplies the tool and its start time; no new IPC.
test("live_activity_above_the_frame", async () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-11-30T08:00:42Z"));
  const { container, unmount } = await composer();
  act(() => useTranscript.getState().load("s-run", [{ seq: 1, at: "2026-11-30T08:00:00Z",
    event: { type: "tool_started", id: "live-tool", name: "Bash", input: { command: "sleep 60" } } }]));
  const line = container.querySelector(".composer-status")!;
  expect(line).toHaveTextContent(/Run sleep 60.*0:42/);
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(line).toHaveTextContent(/Run sleep 60.*0:43/);
  act(() => useTranscript.getState().append("s-run", { seq: 2, at: "2026-11-30T08:00:43Z",
    event: { type: "tool_finished", id: "live-tool", ok: true, output_preview: "" } }));
  expect(line).not.toHaveTextContent("sleep 60");
  expect(line).toHaveTextContent("Working");
  unmount();
  expect(vi.getTimerCount()).toBe(0);
});

// S-VI-19
test("composer_has_no_caret_and_a_soft_frame", async () => {
  const { container } = await composer();
  expect(container.querySelector(".compose-mark")).toBeNull();
  expect(screen.getByRole("textbox")).toBeInTheDocument();
  const frame = /\.compose\s*\{([^}]*)\}/.exec(composerCss)?.[1] ?? "";
  expect(frame).toMatch(/border-radius:\s*var\(--radius-xl\)/);
  expect(frame).toMatch(/background:\s*var\(--composer-bg\)/);
  expect(frame).toMatch(/border:\s*1px solid var\(--border\)/);
  expect(frame).toMatch(/box-shadow:\s*var\(--composer-shadow\)/);
  expect(composerCss).toMatch(/\.compose:focus-within\s*\{[^}]*var\(--ring-halo\)/);
});

// S-VI-19
test("stop_is_round", async () => {
  const { container } = await composer();
  expect(container.querySelector("button.send.stop")).toBeInTheDocument();
  expect(toolbarCss).toMatch(/\.ctools \.send\s*\{[^}]*width:\s*var\(--h-sm\);[^}]*height:\s*var\(--h-sm\)/);
  expect(toolbarCss).toMatch(/\.ctools \.send\s*\{[^}]*border-radius:\s*var\(--radius-full\)/);
});

// S-VI-9: message-first card, location remains available below it.
test("message first and attachment first with location outside the card", async () => {
  const { container } = await composer("s-wait");
  const frame = container.querySelector<HTMLElement>(".compose")!;
  const location = container.querySelector<HTMLElement>(".prompt-line")!;
  expect(frame).not.toContainElement(location);
  expect(frame.nextElementSibling).toContainElement(location);
  expect(frame.querySelector("textarea")).toBe(screen.getByRole("textbox"));
  expect(container.querySelector(".ctools button")).toHaveAccessibleName("Attach files");
  expect(container.querySelector(".ctools button svg g path:first-child")).toHaveAttribute("d", "M5 12h14");
});
