import { act, screen, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { wireStores } from "../../state/wire";
import type { Session } from "../../bindings/Session";
import { renderWithApi } from "../../test/render";
import { RECORDED_CLAUDE_MODELS, RECORDED_CODEX_MODELS } from "../../ipc/recordedModels";
import { ComposerToolbar } from "./ComposerToolbar";
import { PermissionCard } from "./PermissionCard";
import toolbarCss from "./toolbar.css?raw";

function Controls() {
  return <ComposerToolbar sessionId="s-wait" />;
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
test("context is absent until data and displays zero as a real reading in the toolbar", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { context_usage: null });
  const { container } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  expect(screen.queryByRole("button", { name: /^Context:/ })).toBeNull();
  expect(container.textContent).not.toContain("—");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, context_usage: { used_tokens: 0, max_tokens: 1000, percent: 0 } }));
  const ring = screen.getByRole("button", { name: "Context: 0%" });
  expect(container.querySelector(".ctools-trailing")).toContainElement(ring);
  expect(ring.querySelector("svg")).toHaveAttribute("width", "16");
  // Beside the model chip, before Send; a small readout with no resting fill of its own.
  const model = screen.getByRole("button", { name: /^Model:/ });
  expect(model.compareDocumentPosition(ring) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(toolbarCss).toMatch(/\.ctools \.composer-context-ring\s*\{[^}]*background:\s*transparent/s);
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
test("model list scrolls after eight rows, independently of the search and slider", async () => {
  const api = new FakeApi();
  api.seed.modelsBySession = { "s-wait": Array.from({ length: 12 }, (_, i) => ({
    value: String(i), display_name: `Model ${i}`, supported_efforts: ["low"], default_effort: null, is_default: i === 0,
  })) };
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  await user.click(await screen.findByRole("button", { name: /^Model: Model 0/ }));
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
test("live catalogs hide effort for a model with none", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: [{ value: "plain", display_name: "Plain", supported_efforts: [], default_effort: null, is_default: true }] }));
  await screen.findByRole("button", { name: "Model: Plain" });
  await user.click(screen.getByRole("button", { name: "Model: Plain" }));
  expect(screen.queryByRole("slider")).toBeNull();
  await user.keyboard("{Escape}");
});

// S-CX-1
test("context focus shows the abbreviated total and progress at the warning threshold", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { context_usage: { used_tokens: 160000, max_tokens: 200000, percent: 80 }, cost_usd: 0.25 });
  renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  const ring = screen.getByRole("button", { name: "Context: 80%" });
  expect(ring).toHaveClass("context-warning");
  // The arc covers the used share of the window.
  expect(ring.querySelector("circle[stroke-dasharray]")).toHaveAttribute("stroke-dasharray", "80 100");
  act(() => ring.focus());
  const tip = within(screen.getByRole("tooltip"));
  expect(tip.getByText("Context 160k/200k")).toBeInTheDocument();
  expect(tip.getByRole("progressbar", { name: "Context" })).toHaveValue(80);
  expect(screen.getByRole("tooltip")).not.toHaveTextContent(/cost|compact|messages/i);
});

// S-CX-1
test("context hover shows the total while the agent is working", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, {
    state: "working", context_usage: { used_tokens: 108700, max_tokens: 400000, percent: 27.175 },
  });
  const { user } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  const ring = screen.getByRole("button", { name: "Context: 27%" });
  expect(ring).toBeEnabled();
  expect(ring).not.toHaveClass("context-warning");
  await user.hover(ring);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("Context 108.7k/400k");
  await user.unhover(ring);
  expect(screen.queryByRole("tooltip")).toBeNull();
});

// S-VI-19: compact permission action and one settings disclosure.
test("only model settings show a disclosure chevron", async () => {
  setLanguage("en");
  const { container, api } = renderWithApi(<Controls />);
  await act(() => useSessions.getState().load(api));
  expect(container.querySelector(".cchip-mode")?.querySelectorAll("svg")).toHaveLength(1);
  expect(container.querySelector(".cchip-model svg:last-child")).toHaveAttribute("width", "12");
  expect(toolbarCss).not.toMatch(/overflow-x:\s*auto/);
});

const sets = (api: FakeApi, name: string) => api.calls.filter(c => c.name === name).map(c => c.args);

async function openMenu(api: FakeApi, setup?: (session: Session) => void, models = RECORDED_CLAUDE_MODELS) {
  api.seed.modelsBySession = { "s-wait": structuredClone(models) };
  if (setup) setup(api.sessions.find(s => s.id === "s-wait")!);
  const view = renderWithApi(<Controls />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  const trigger = await screen.findByRole("button", { name: /^Model: / });
  await view.user.click(trigger);
  return { ...view, trigger };
}

// S-MD-1: one row per model, named by version and keyed by the full id; the default carries a tag, with no row of
// its own; older versions fold under "Thêm model (N)" and search reaches them.
test("recorded Claude rows are versions, the default is a tag and older ones fold", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const { user } = await openMenu(api, s => Object.assign(s, { model: null, effort: null }));
  const options = () => screen.getAllByRole("option").map(row => row.textContent);
  expect(options()).toEqual(["Opus 5.5 mặc định", "Fable 5.2", "Sonnet 5.5", "Haiku 5.5", "Thêm model (9)"]);
  expect(screen.getByRole("option", { name: "Opus 5.5 mặc định" })).toHaveAttribute("aria-selected", "true");
  await user.click(screen.getByRole("option", { name: "Thêm model (9)" }));
  expect(options()).toContain("Opus 4.6");
  expect(options().indexOf("Fable 5.1")).toBeGreaterThan(options().indexOf("Thêm model (9)"));
  await user.click(screen.getByRole("option", { name: "Thêm model (9)" }));
  expect(options()).not.toContain("Opus 4.6");
  await user.keyboard("4.6");
  expect(options()).toEqual(["Opus 4.6", "Sonnet 4.6"]);
  await user.click(screen.getByRole("option", { name: "Opus 4.6" }));
  expect(sets(api, "sessionSetModelSettings").at(-1)).toEqual(["s-wait", "claude-opus-4-6", null]);
  // The menu stays open after a pick, so the effort can be set next.
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  expect(await screen.findByRole("option", { name: "Opus 4.6" })).toHaveAttribute("aria-selected", "true");
});

// S-MD-1: a model saved by its alias (before rows were keyed by full id) is the row that alias runs.
test("a saved alias checks its versioned row and names the chip by version", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const { trigger } = await openMenu(api, s => Object.assign(s, { model: "opus", effort: "high" }));
  expect(trigger).toHaveTextContent("Opus 5.5 · High");
  expect(trigger).toHaveAccessibleName("Model: Opus 5.5; reasoning: High");
  expect(screen.getByRole("option", { name: "Opus 5.5 default" })).toHaveAttribute("aria-selected", "true");
});

// S-MD-1: the chip says what runs; an unknown effort is left out rather than called "default".
test("the chip leaves out an unknown effort and shows Codex's default effort", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  api.seed.modelsBySession = { "s-wait": structuredClone(RECORDED_CLAUDE_MODELS) };
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: null, effort: null });
  const { container } = renderWithApi(<Controls />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  const trigger = await screen.findByRole("button", { name: "Model: Opus 5.5" });
  expect(trigger).toHaveTextContent(/^Opus 5\.5$/);
  expect(container.querySelector(".cchip-effort-value")).toBeNull();
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, effort: "high" }));
  expect(trigger).toHaveTextContent("Opus 5.5 · Cao");
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, agent: "codex", effort: null }));
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: RECORDED_CODEX_MODELS }));
  expect(await screen.findByRole("button", { name: "Model: GPT-6.2-Sol; suy luận: Thấp" })).toBeInTheDocument();
});

// S-MD-1: the effort row: the label first, in a column as wide as its longest label; stops are the model's own levels.
test("the effort row puts its label first and stops only at the model's levels", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const { user, container } = await openMenu(api, s => Object.assign(s, { model: "claude-opus-4-6", effort: "high" }));
  const row = container.ownerDocument.querySelector(".composer-effort")!;
  const label = row.querySelector(".composer-effort-label")!;
  expect(row.firstElementChild).toBe(label);
  expect(label.querySelector("[data-current]")).toHaveTextContent("Cao");
  // The column is sized by every label it can show, so the track never moves.
  expect([...label.querySelectorAll("[aria-hidden='true']")].map(e => e.textContent)).toEqual(["Thấp", "Trung bình", "Cao", "Tối đa"]);
  expect(toolbarCss).toMatch(/\.composer-effort-label > \*\s*\{[^}]*grid-area:\s*1 \/ 1/s);
  const slider = screen.getByRole("slider", { name: "Mức suy luận" });
  expect(slider).toHaveAttribute("max", "3");
  expect(slider).toHaveValue("2");
  await user.tab();
  expect(slider).toHaveFocus();
  await user.keyboard("{ArrowRight}");
  expect(sets(api, "sessionSetModelSettings").at(-1)).toEqual(["s-wait", "claude-opus-4-6", "max"]);
  // Opus 4.6 has neither Fast nor Ultracode.
  expect(screen.queryByRole("button", { name: "Nhanh" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Ultracode" })).toBeNull();
});

// S-MD-1: an unknown effort has no thumb until a stop is picked; it is not a stop of its own.
test("an unset effort shows no thumb and the first key picks a real level", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const { user } = await openMenu(api, s => Object.assign(s, { model: null, effort: null }));
  const slider = screen.getByRole("slider", { name: "Effort" });
  expect(slider).toHaveAttribute("max", "4");
  expect(slider).toHaveAttribute("data-unset", "true");
  expect(slider).toHaveAttribute("aria-valuetext", "Default");
  await user.tab();
  await user.keyboard("{ArrowRight}");
  expect(sets(api, "sessionSetModelSettings").at(-1)).toEqual(["s-wait", null, "low"]);
});

// S-MD-1: Fast where the model offers it; the chip says so.
test("Fast is a toggle where the model offers it and the chip shows it", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const { user, trigger } = await openMenu(api, s => Object.assign(s, { model: "claude-opus-5-5", effort: "high" }));
  const fast = screen.getByRole("button", { name: "Nhanh" });
  expect(fast).toHaveAttribute("aria-pressed", "false");
  await user.click(fast);
  expect(sets(api, "sessionSetFast").at(-1)).toEqual(["s-wait", true]);
  expect(await screen.findByRole("button", { name: "Nhanh" })).toHaveAttribute("aria-pressed", "true");
  expect(trigger).toHaveTextContent("Opus 5.5 · Cao · Nhanh");
  expect(trigger).toHaveAccessibleName("Model: Opus 5.5; suy luận: Cao; Nhanh");
  await user.click(screen.getByRole("option", { name: "Sonnet 5.5" }));
  expect(await screen.findByRole("option", { name: "Sonnet 5.5" })).toHaveAttribute("aria-selected", "true");
  expect(screen.queryByRole("button", { name: "Nhanh" })).toBeNull();
  expect(trigger).not.toHaveTextContent("Nhanh");
});

// S-MD-1: Ultracode where the model offers xhigh; off brings back the effort chosen before it.
test("Ultracode is effort xhigh plus ultracode and turning it off restores the last effort", async () => {
  setLanguage("en");
  const api = new FakeApi();
  const { user, trigger } = await openMenu(api, s => Object.assign(s, { model: "claude-opus-5-5", effort: "medium" }));
  const ultracode = screen.getByRole("button", { name: "Ultracode" });
  expect(ultracode).toHaveAttribute("aria-pressed", "false");
  await user.click(ultracode);
  expect(sets(api, "sessionSetModelSettings").at(-1)).toEqual(["s-wait", "claude-opus-5-5", "ultracode"]);
  expect(await screen.findByRole("button", { name: "Ultracode" })).toHaveAttribute("aria-pressed", "true");
  expect(trigger).toHaveTextContent("Opus 5.5 · Ultracode");
  const slider = screen.getByRole("slider", { name: "Effort" });
  expect(slider.closest(".composer-effort-slider")).toHaveClass("composer-effort-dimmed");
  expect(slider).toHaveValue("3");
  await user.click(screen.getByRole("button", { name: "Ultracode" }));
  expect(sets(api, "sessionSetModelSettings").at(-1)).toEqual(["s-wait", "claude-opus-5-5", "medium"]);
  expect(await screen.findByRole("button", { name: "Ultracode" })).toHaveAttribute("aria-pressed", "false");
});

// S-MD-1: Codex has the same menu; its Fast is the speed tier; it has no Ultracode.
test("Codex uses the same menu with its speed tier as Fast", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const { user } = await openMenu(api, s => Object.assign(s, { agent: "codex", model: null, effort: null }), RECORDED_CODEX_MODELS);
  expect(screen.getAllByRole("option").map(row => row.textContent))
    .toEqual(["GPT-6.2-Sol mặc định", "GPT-6.2-Astra", "GPT-6.1 Terra", "GPT-6-Luna", "Thêm model (4)"]);
  expect(screen.getByRole("slider", { name: "Mức suy luận" })).toHaveAttribute("aria-valuetext", "Thấp");
  expect(screen.queryByRole("button", { name: "Ultracode" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Nhanh" }));
  expect(sets(api, "sessionSetFast").at(-1)).toEqual(["s-wait", true]);
});

// S-MD-1: while the agent has not listed its models yet, the menu says it is loading them.
test("the menu says the models are loading until the catalog arrives", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: null, effort: null, state: "starting" });
  const { user } = renderWithApi(<Controls />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  await user.click(await screen.findByRole("button", { name: "Model: Model mặc định" }));
  expect(screen.getByRole("status")).toHaveTextContent("Đang tải model…");
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: RECORDED_CLAUDE_MODELS }));
  expect(screen.queryByText("Đang tải model…")).toBeNull();
  expect(screen.getByRole("option", { name: "Opus 5.5 mặc định" })).toBeInTheDocument();
});

// S-MD-1
test("model search folds accents, moves through matches, keeps the menu open on Enter, and Escape returns focus", async () => {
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
  const trigger = await screen.findByRole("button", { name: /^Model: Opus/ });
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
  expect(sets(api, "sessionSetModelSettings").at(-1)).toEqual(["s-wait", "b", null]);
  expect(screen.getByRole("dialog")).toBeInTheDocument();
  expect(search).toHaveFocus();
  await user.keyboard("zzz");
  expect(screen.getByRole("status")).toHaveTextContent("No matching model");
  expect(screen.queryAllByRole("option")).toHaveLength(0);
  await user.keyboard("{Enter}{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(trigger).toHaveFocus();
});
