import { act, screen, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { ComposerToolbar } from "./ComposerToolbar";
import { ContextChip } from "./AgentControls";
import { PermissionCard } from "./PermissionCard";
import toolbarCss from "./toolbar.css?raw";

function Controls() {
  const session = useSessions(s => s.byId["s-wait"]);
  return <><ComposerToolbar sessionId="s-wait" />{session ? <ContextChip session={session} /> : null}</>;
}

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

// S-MD-1, S-PM-1: settings consume one action, without hiding effective values.
test("one plain model and reasoning trigger retains translated effective values", async () => {
  setLanguage("vi");
  const { container, api } = renderWithApi(<Controls />);
  await act(() => useSessions.getState().load(api));
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, model: "long-model (recommended)", effort: "high" }));
  const trigger = screen.getByRole("button", { name: "Model: long-model; suy luận: Cao" });
  expect(trigger).toHaveTextContent("long-model");
  expect(trigger).toHaveTextContent("Cao");
  expect(trigger).not.toHaveTextContent("(recommended)");
  expect(container.querySelector(".cchip-effort")).toBeNull();
  expect(container.querySelector(".cchip-mode")).toHaveTextContent("");
  expect(container.querySelector(".cchip-mode")?.textContent).toBe("");
});

// S-CX-1: P4 C6: no placeholder meter before a real reading, including a zero reading.
test("context is absent until data and displays zero as a real reading", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { context_usage: null });
  const { container } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  expect(screen.queryByRole("button", { name: /^Context:/ })).toBeNull();
  expect(container.textContent).not.toContain("—");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, context_usage: { used_tokens: 0, max_tokens: 1000, percent: 0 } }));
  expect(screen.getByRole("button", { name: "Context: 0%" })).toBeInTheDocument();
});

// S-MD-1
test("the toolbar shows saved model and effort before an agent offers its catalog", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: "saved-model", effort: "high" });
  renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  expect(screen.getByRole("button", { name: "Model: saved-model; reasoning: High" })).toBeInTheDocument();

});

// S-PM-4
test("the existing permission card offers always allow only when supplied", async () => {
  setLanguage("en");
  const { user, api } = renderWithApi(<PermissionCard sessionId="s-perm" request={{ seq: 1, at: new Date().toISOString(), event: {
    type: "permission_requested", request_id: "p", tool: "Write", input: {}, reason: null,
    deadline: new Date(Date.now() + 60000).toISOString(), ...{ choices: [{ type: "allow_always" }] },
  } }} />);
  expect(document.querySelectorAll(".permcard .btn-default")).toHaveLength(1);
  expect(screen.getByRole("button", { name: /^Deny/ })).toHaveClass("btn-outline");
  expect(screen.getByRole("button", { name: "Always allow" })).toHaveClass("btn-ghost");
  await user.click(screen.getByRole("button", { name: "Always allow" }));
  expect(api.calls.filter(c => c.name === "sessionPermission")).toHaveLength(0); // no peek matches request p yet
  await user.click(screen.getByRole("button", { name: "Press again to allow" }));
  expect(api.calls.filter(c => c.name === "sessionPermission").at(-1)?.args).toEqual(["s-perm", "p", { type: "allow_always" }]);
});

// S-MD-1
test("the catalog limits efforts and changing model clears an unsupported effort", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.modelsBySession = { "s-wait": [
    { value: "fast", display_name: "Fast", supported_efforts: ["low", "medium"], default_effort: "low", is_default: true },
    { value: "deep", display_name: "Deep", supported_efforts: ["high"], default_effort: "high", is_default: false },
  ] };
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: "fast", effort: "medium" });
  const { user } = renderWithApi(<Controls />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  await screen.findByRole("button", { name: "Model: Fast; reasoning: Medium" });
  await user.click(screen.getByRole("button", { name: "Model: Fast; reasoning: Medium" }));
  expect(screen.getByRole("slider", { name: "Effort" })).toHaveAttribute("max", "2");
  await user.click(screen.getByRole("option", { name: "Deep" }));
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "deep", null]);
  await screen.findByRole("button", { name: "Model: Deep; reasoning: High" });
  await user.click(screen.getByRole("button", { name: "Model: Deep; reasoning: High" }));
  const slider = screen.getByRole("slider", { name: "Effort" });
  expect(slider).toHaveAttribute("max", "1");
  expect(slider).toHaveValue("0");
  expect(slider).toHaveAttribute("aria-valuetext", "Default effort");
  await user.tab();
  expect(slider).toHaveFocus();
  await user.keyboard("{ArrowRight}");
  expect(slider).toHaveValue("1");
  expect(slider).toHaveAttribute("aria-valuetext", "High");
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "deep", "high"]);
  await user.keyboard("{ArrowLeft}");
  expect(slider).toHaveAttribute("aria-valuetext", "Default effort");
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "deep", null]);
});

// S-MD-1: keyboard users can distinguish the two reset actions and their effects.
test.each([
  ["vi", "Mặc định", "Mức suy luận", "Suy luận mặc định"],
  ["en", "Default", "Effort", "Default effort"],
] as const)("default actions have distinct names and saves in %s", async (language, modelDefault, effortLabel, effortDefault) => {
  setLanguage(language);
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: "fast", effort: "medium" });
  api.seed.modelsBySession = { "s-wait": [
    { value: "fast", display_name: "Fast", supported_efforts: ["low", "medium"], default_effort: "low", is_default: false },
    { value: "deep", display_name: "Deep", supported_efforts: ["high"], default_effort: "high", is_default: true },
  ] };
  const { user } = renderWithApi(<Controls />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  await user.click(await screen.findByRole("button", { name: /^Model: Fast;/ }));
  const options = within(screen.getByRole("listbox"));
  expect(options.getAllByRole("option").map(row => row.textContent)).toEqual([`${modelDefault} · Deep`, "Fast"]);
  expect(options.getByRole("option", { name: "Fast" })).toHaveAttribute("aria-selected", "true");
  const slider = screen.getByRole("slider", { name: effortLabel });
  await user.tab();
  expect(slider).toHaveFocus();
  await user.keyboard("{Home}");
  expect(slider).toHaveAttribute("aria-valuetext", effortDefault);
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "fast", null]);
  await user.click(options.getByRole("option", { name: `${modelDefault} · Deep` }));
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", null, null]);
  const trigger = await screen.findByRole("button", { name: /^Model: Deep;/ });
  await user.click(trigger);
  expect(screen.getByRole("option", { name: `${modelDefault} · Deep` })).toHaveAttribute("aria-selected", "true");
});

// S-MD-1: an unset model/effort shows what the CLI will actually use, never two chips reading "Default"
test("default model and effort chips name the resolved values", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: null, effort: null });
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  // Before the agent reports, both saved defaults remain accessible.
  await screen.findByRole("button", { name: "Model: Model mặc định; suy luận: Suy luận mặc định" });
  // Claude: the "default" alias resolves to a listed model; effort has no reported default
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: [
    { value: "default", display_name: "Default (recommended)", supported_efforts: ["low", "medium"], default_effort: null, is_default: true, resolved_model: "claude-opus-5-5" },
    { value: "opus", display_name: "Opus 5.5", supported_efforts: ["low", "medium"], default_effort: null, is_default: false, resolved_model: "claude-opus-5-5" },
  ] }));
  const trigger = await screen.findByRole("button", { name: "Model: Opus 5.5; suy luận: Suy luận mặc định" });
  await user.click(trigger);
  expect(screen.getAllByRole("option").map(row => row.textContent)).toEqual(["Mặc định · Opus 5.5", "Opus 5.5"]);
  expect(screen.getByRole("option", { name: "Mặc định · Opus 5.5" })).toHaveAttribute("aria-selected", "true");
  expect(screen.getByRole("option", { name: "Opus 5.5" })).toHaveAttribute("aria-selected", "false");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, model: "default" }));
  expect(trigger).toHaveTextContent("Opus 5.5");
  expect(screen.getByRole("option", { name: "Mặc định · Opus 5.5" })).toHaveAttribute("aria-selected", "true");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, model: null }));
  await user.keyboard("{Escape}");
  // Codex: the default model is itself listed and carries its default effort
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: [
    { value: "small", display_name: "Small", supported_efforts: ["low", "medium"], default_effort: "medium", is_default: true },
  ] }));
  await screen.findByRole("button", { name: "Model: Small; suy luận: Trung bình" });
});

// S-MD-1
test("model search folds accents, moves through matches, and returns focus on Enter or Escape", async () => {
  setLanguage("en");
  const api = new FakeApi();
  api.seed.modelsBySession = { "s-wait": [
    { value: "a", display_name: "Sơn A", supported_efforts: ["low"], default_effort: null, is_default: false },
    { value: "b", display_name: "Són B", supported_efforts: ["low"], default_effort: null, is_default: false },
    { value: "c", display_name: "Opus", supported_efforts: ["low"], default_effort: null, is_default: true },
  ] };
  const { user } = renderWithApi(<Controls />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  const trigger = await screen.findByRole("button", { name: /^Model: Opus;/ });
  await user.click(trigger);
  const search = screen.getByRole("combobox", { name: "Search models" });
  expect(search).toHaveFocus();
  await user.keyboard("sON");
  expect(screen.getAllByRole("option").map(row => row.textContent)).toEqual(["Sơn A", "Són B"]);
  await user.keyboard("{ArrowDown}");
  expect(search).toHaveAttribute("aria-activedescendant", screen.getByRole("option", { name: "Són B" }).id);
  await user.keyboard("{ArrowUp}");
  expect(search).toHaveAttribute("aria-activedescendant", screen.getByRole("option", { name: "Sơn A" }).id);
  await user.keyboard("{ArrowDown}{Enter}");
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "b", null]);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(trigger).toHaveFocus();
  await user.click(trigger);
  await user.keyboard("zzz");
  expect(screen.getByRole("status")).toHaveTextContent("No matching model");
  expect(screen.queryAllByRole("option")).toHaveLength(0);
  await user.keyboard("{Enter}{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(trigger).toHaveFocus();
});

// S-MD-1
test("model list scrolls after eight rows, independently of the search and slider", async () => {
  const api = new FakeApi();
  api.seed.modelsBySession = { "s-wait": Array.from({ length: 12 }, (_, i) => ({
    value: String(i), display_name: `Model ${i}`, supported_efforts: ["low"], default_effort: null, is_default: i === 0,
  })) };
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  await user.click(await screen.findByRole("button", { name: /^Model: Model 0;/ }));
  const list = screen.getByRole("listbox");
  expect(within(list).getAllByRole("option")).toHaveLength(12);
  expect(list).not.toContainElement(screen.getByRole("combobox"));
  expect(list).not.toContainElement(screen.getByRole("slider"));
  // Chromium makes a scrolling box a Tab stop; arrows in the search reach the rows, so Tab goes on to the slider.
  expect(list).toHaveAttribute("tabindex", "-1");
  expect(toolbarCss).toMatch(/\.composer-model-list\s*\{[^}]*max-height:\s*min\(256px, 60vh\)[^}]*overflow-y:\s*auto/s);
});

// S-PM-4
test("without protocol choices the permission card has only the usual two actions", () => {
  setLanguage("en");
  renderWithApi(<PermissionCard sessionId="s-perm" request={{ seq: 1, at: new Date().toISOString(), event: {
    type: "permission_requested", request_id: "p", tool: "Write", input: {}, reason: null, deadline: new Date().toISOString(),
  } }} />);
  expect(screen.getAllByRole("button")).toHaveLength(2);
});

// S-PM-4
test("Codex offers exactly its supplied session and rule decisions", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const request = { seq: 1, at: new Date().toISOString(), event: {
    type: "permission_requested" as const, request_id: "p", tool: "Bash", input: { command: "git status" }, reason: null,
    deadline: new Date(Date.now() + 60000).toISOString(), choices: [{ type: "allow_for_session" as const }, { type: "allow_with_execpolicy" as const }],
  } };
  api.seed.transcripts["s-perm"] = [request];
  const { user } = renderWithApi(<PermissionCard sessionId="s-perm" request={request} />, api);
  expect(screen.getByRole("button", { name: "Cho phép cả phiên" })).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Cho phép kèm quy tắc" }));
  expect(api.calls.filter(c => c.name === "sessionPermission").at(-1)?.args).toEqual(["s-perm", "p", { type: "allow_with_execpolicy" }]);
});

// S-MD-1, S-CX-1
test("live catalogs hide effort for a model with none, and context below 80 is neutral", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: [{ value: "plain", display_name: "Plain", supported_efforts: [], default_effort: null, is_default: true }] }));
  await screen.findByRole("button", { name: "Model: Plain" });
  await user.click(screen.getByRole("button", { name: "Model: Plain" }));
  expect(screen.queryByRole("slider")).toBeNull();
  await user.keyboard("{Escape}");
  const session = { ...api.sessions.find(s => s.id === "s-wait")!, context_usage: { used_tokens: 790, max_tokens: 1000, percent: 79 } };
  act(() => useSessions.getState().upsert(session));
  const chip = screen.getByRole("button", { name: "Context: 79%" });
  expect(chip).not.toHaveClass("context-warning");
  await user.click(chip);
  expect(screen.getByRole("menuitem", { name: "Compact now" })).toBeInTheDocument();
});

// S-CX-1, S-CX-2
test("context at 80 percent warns, shows estimated cost, and offers compact", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { context_usage: { used_tokens: 160000, max_tokens: 200000, percent: 80 }, cost_usd: 0.25 });
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  const chip = screen.getByRole("button", { name: "Context: 80%" });
  expect(chip).toHaveClass("context-warning");
  act(() => chip.focus());
  expect(screen.getByRole("tooltip")).toHaveTextContent("160,000 / 200,000");
  expect(screen.getByRole("tooltip")).toHaveTextContent("$0.25 (estimated)");
  await user.click(chip);
  await user.click(within(screen.getByRole("menu", { name: "Context" })).getByRole("menuitem", { name: "Compact now" }));
  expect(api.calls.filter(c => c.name === "sessionCompact")).toHaveLength(1);
});

// S-VI-19: compact permission action and one settings disclosure.
test("only model settings and usage disclose menus with chevrons", async () => {
  setLanguage("en");
  const { container, api } = renderWithApi(<Controls />);
  await act(() => useSessions.getState().load(api));
  expect(container.querySelector(".cchip-mode")?.querySelectorAll("svg")).toHaveLength(1);
  expect(container.querySelector(".cchip-model svg:last-child")).toHaveAttribute("width", "12");
  expect(toolbarCss).not.toMatch(/overflow-x:\s*auto/);
});
