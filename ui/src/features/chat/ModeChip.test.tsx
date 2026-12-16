import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useHosts } from "../../state/hosts";
import { useProjects } from "../../state/projects";
import { useSessions } from "../../state/sessions";
import { useSettings } from "../../state/settings";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { useFlash } from "../../ui/flash";
import * as ModeControls from "./ModeChip";
import toolbarCss from "./toolbar.css?raw";
import { ChatView } from "../../next/ChatView";

let off: (() => void) | undefined;
afterEach(() => {
  off?.();
  off = undefined;
});

/** The chat view of `sessionId` with the stores `App` would have loaded, and the core's events wired as `App` does. */
async function renderChat(sessionId: string, api = new FakeApi()) {
  const view = renderWithApi(<ChatView sessionId={sessionId} />, api);
  await act(async () => {
    await Promise.all([useProjects.getState().load(api), useHosts.getState().load(api), useSessions.getState().load(api)]);
    useSettings.getState().set(await api.settingsGet());
  });
  off = wireStores(api);
  return view;
}

const chip = (mode: string) => screen.getByRole("button", { name: `Permission mode: ${mode}` });
const menu = () => screen.getByRole("menu", { name: "Permission mode" });

// S-PM-1
test("the chip in the toolbar of the box says the mode of the session, and its tooltip what that lets the agent do", async () => {
  setLanguage("en");
  await renderChat("s-wait");
  act(() => chip("Ask before changes").focus());
  expect(screen.getByRole("tooltip")).toHaveTextContent("Asks before it edits files or runs commands");
});

// S-PM-1
test("the menu lists the modes Claude can have, the current one checked", async () => {
  setLanguage("en");
  const { user } = await renderChat("s-wait");
  await user.click(chip("Ask before changes"));
  const items = within(menu()).getAllByRole("menuitemradio");
  expect(items.map(i => i.textContent)).toEqual(["Ask before changes", "Auto-approve file edits", "Plan first", "Bypass permission checks"]);
  expect(items.map(i => i.getAttribute("aria-checked"))).toEqual(["true", "false", "false", "false"]);
});

// S-PM-1
test("Codex has no plan mode, and says what accept edits means for it", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.sessions.find(s => s.id === "s-wait")!.agent = "codex";
  const { user } = await renderChat("s-wait", api);
  await user.click(chip("Ask before changes"));
  expect(within(menu()).getAllByRole("menuitemradio").map(i => i.textContent)).toEqual(["Ask before changes", "Auto-approve file edits", "Bypass permission checks"]);
  await user.click(within(menu()).getByRole("menuitemradio", { name: "Auto-approve file edits" }));
  const changed = await screen.findByRole("button", { name: "Permission mode: Auto-approve file edits" });
  act(() => { changed.blur(); changed.focus(); });
  expect(screen.getByRole("tooltip")).toHaveTextContent("project sandbox");
});

// S-PM-1
test("picking a mode asks the core, and the chip and the transcript follow what the core announces", async () => {
  setLanguage("en");
  const { api, user } = await renderChat("s-wait");
  await user.click(chip("Ask before changes"));
  await user.click(within(menu()).getByRole("menuitemradio", { name: "Plan first" }));
  expect(api.calls.filter(c => c.name === "sessionSetPermissionMode")).toEqual([{ name: "sessionSetPermissionMode", args: ["s-wait", "plan"] }]);
  expect(screen.queryByRole("menu")).toBeNull();
  await waitFor(() => expect(chip("Plan first")).toBeInTheDocument());
  expect(screen.getByText("Permission mode: plan first")).toBeInTheDocument();
});

// S-PM-2
test("bypass is red and takes two presses in the menu: the first only shows what it means", async () => {
  setLanguage("en");
  const { api, user } = await renderChat("s-wait");
  await user.click(chip("Ask before changes"));
  await user.click(within(menu()).getByRole("menuitemradio", { name: "Bypass permission checks" }));
  const warning = within(menu()).getByRole("menuitemradio", { name: "Claude Code will edit files and run commands without asking. Select again to confirm" });
  expect(api.calls.some(c => c.name === "sessionSetPermissionMode")).toBe(false);
  await user.click(warning);
  expect(api.calls.filter(c => c.name === "sessionSetPermissionMode")).toEqual([{ name: "sessionSetPermissionMode", args: ["s-wait", "bypass"] }]);
  const red = await screen.findByRole("button", { name: "Permission mode: Bypass permission checks" });
  expect(red).toHaveClass("mode-bypass");
});

// S-PM-2
test("leaving the menu after the first press on bypass changes nothing", async () => {
  setLanguage("en");
  const { api, user } = await renderChat("s-wait");
  await user.click(chip("Ask before changes"));
  await user.click(within(menu()).getByRole("menuitemradio", { name: "Bypass permission checks" }));
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
  expect(api.calls.some(c => c.name === "sessionSetPermissionMode")).toBe(false);
  expect(chip("Ask before changes")).toBeInTheDocument();
});

// S-PM-2
test("going back from bypass is one press: nothing is risked by it", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.sessions.find(s => s.id === "s-wait")!.permission_mode = "bypass";
  const { user } = await renderChat("s-wait", api);
  await user.click(chip("Bypass permission checks"));
  await user.click(within(menu()).getByRole("menuitemradio", { name: "Ask before changes" }));
  expect(await screen.findByRole("button", { name: "Permission mode: Ask before changes" })).not.toHaveClass("mode-bypass");
});

// S-PM-1
test("a refusal of the core is shown and the chip stays as it was", async () => {
  setLanguage("en");
  const { api, user } = await renderChat("s-wait");
  api.failNext("sessionSetPermissionMode", "[session_mode_unavailable] This session cannot be put in plan mode");
  await user.click(chip("Ask before changes"));
  await user.click(within(menu()).getByRole("menuitemradio", { name: "Plan first" }));
  await waitFor(() => expect(useFlash.getState().messages.at(-1)).toMatchObject({ text: "This session doesn't support changing modes", detail: "This session cannot be put in plan mode" }));
  expect(chip("Ask before changes")).toBeInTheDocument();
});

// S-PM-1
test("a terminal session has no message box, so no chip", async () => {
  setLanguage("en");
  const { container } = await renderChat("s-sleep");
  expect(container.querySelector(".ctools")).toBeNull();
});

// Each mode stays visually identifiable without using text width in the composer.
test("each mode has its own shield icon and bypass retains destructive ink", async () => {
  expect((ModeControls as unknown as { modeIcons: Record<string, string> }).modeIcons).toEqual({
    ask: "shield-ask", accept_edits: "shield-check", plan: "shield-plan", bypass: "shield-alert",
  });
  setLanguage("en");
  const { user } = await renderChat("s-wait");
  expect(chip("Ask before changes").textContent).toBe("");
  await user.click(chip("Ask before changes"));
  const choices = within(menu()).getAllByRole("menuitemradio");
  expect(new Set(choices.map(row => row.querySelector("svg:last-of-type g")?.innerHTML)).size).toBe(4);
  expect(choices.at(-1)).toHaveClass("danger");
  expect(toolbarCss).toMatch(/\.cchip.mode-bypass\s*\{[^}]*var\(--destructive-text\)/);
});
