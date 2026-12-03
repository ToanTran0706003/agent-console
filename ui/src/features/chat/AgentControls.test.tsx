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
import tokensCss from "../../styles/tokens.css?raw";
import primitivesCss from "../../ui/primitives.css?raw";

function Controls() {
  const session = useSessions(s => s.byId["s-wait"]);
  return <><ComposerToolbar sessionId="s-wait" />{session ? <ContextChip session={session} /> : null}</>;
}

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

// S-MD-1, S-PM-1: P4 consistency C1/C2/C5, including both ends of changing values.
test("toolbar values keep fixed boxes, use primitives and show only translated values", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  const { container } = renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  const original = useSessions.getState().byId["s-wait"]!;
  const stylesheet = document.createElement("style");
  stylesheet.textContent = tokensCss + primitivesCss + toolbarCss;
  document.head.appendChild(stylesheet);
  let firstShapes: string[][] | undefined;
  try {
  for (const values of [
    { model: "a", effort: "low", permission_mode: "ask" as const },
    { model: "a very long CLI model display name (recommended)", effort: "medium", permission_mode: "bypass" as const },
  ]) {
    act(() => useSessions.getState().upsert({ ...original, ...values }));
    const mode = container.querySelector(".cchip-mode")!;
    const model = container.querySelector(".cchip-model")!;
    const effort = container.querySelector(".cchip-effort")!;
    for (const chip of [mode, model, effort]) {
      expect(chip).not.toBeNull();
      expect(chip).toHaveClass("cchip", "btn", "btn-ghost", "btn-xs");
      expect(chip.textContent).not.toContain(":");
      expect(chip.textContent).not.toContain("(recommended)");
      expect(chip).toHaveAttribute("aria-label");
      expect(chip).not.toHaveAttribute("title");
    }
    expect(effort).toHaveTextContent(values.effort === "low" ? "Thấp" : "Trung bình");
    // C1: the box is sized by every option (the `.cchip-sizer` cells), so it is the same whatever value is shown
    const shapes = [mode, model, effort].map(chip => {
      const style = getComputedStyle(chip);
      return [[...chip.querySelectorAll(".cchip-sizer")].map(sizer => sizer.getAttribute("data-option")).join("|"), style.height, style.borderRadius, style.padding, style.fontSize, style.lineHeight, style.fontWeight, style.gap];
    });
    expect(shapes.map(shape => shape.slice(1))).toEqual([shapes[0]!.slice(1), shapes[0]!.slice(1), shapes[0]!.slice(1)]);
    if (firstShapes) expect(shapes.map(s => s.slice(1))).toEqual(firstShapes.map(s => s.slice(1)));
    if (firstShapes) expect(shapes[0]![0]).toBe(firstShapes[0]![0]); // the mode sizer does not follow the value
    firstShapes = shapes;
  }
  } finally { stylesheet.remove(); }
  // app-owned labels are never cut (CEO 09:22 #3, "Suy luận mặc đ…"); only the CLI-named model chip is capped
  for (const name of ["mode", "effort"]) expect(toolbarCss).not.toMatch(new RegExp(`\\.cchip-${name}\\s*\\{[^}]*max-width`));
  expect(toolbarCss).toMatch(/\.cchip-model\s*\{[^}]*max-width:\s*200px/);
  expect(toolbarCss).toMatch(/\.cchip-context\s*\{[^}]*width:\s*112px/);
  expect(primitivesCss).toMatch(/\.cchip-label > \*\s*\{[^}]*grid-area:\s*1 \/ 1/);
  expect(primitivesCss).toMatch(/\.cchip-sizer::after\s*\{[^}]*content:\s*attr\(data-option\)/);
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
  expect(screen.getByRole("button", { name: "Model: saved-model" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Effort: High" })).toBeInTheDocument();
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
  await screen.findByRole("button", { name: "Model: Fast" });
  await user.click(screen.getByRole("button", { name: "Effort: Medium" }));
  expect(within(screen.getByRole("menu", { name: "Effort" })).getAllByRole("menuitemradio").map(e => e.textContent)).toEqual(["Default", "Low", "Medium"]);
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Model: Fast" }));
  await user.click(screen.getByRole("menuitemradio", { name: "Deep" }));
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "deep", null]);
  await screen.findByRole("button", { name: "Effort: High" });
  await user.click(screen.getByRole("button", { name: "Effort: High" }));
  expect(within(screen.getByRole("menu", { name: "Effort" })).getAllByRole("menuitemradio").map(e => e.textContent)).toEqual(["Default", "High"]);
  await user.click(screen.getByRole("menuitemradio", { name: "High" }));
  await screen.findByRole("button", { name: "Effort: High" });
});

// S-MD-1: an unset model/effort shows what the CLI will actually use, never two chips reading "Default"
test("default model and effort chips name the resolved values", async () => {
  setLanguage("vi");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: null, effort: null });
  renderWithApi(<Controls />, api);
  await act(() => useSessions.getState().load(api));
  // before the agent reports: the control's own name, so the two chips still differ
  await screen.findByRole("button", { name: "Model: Model mặc định" });
  screen.getByRole("button", { name: "Mức suy luận: Suy luận mặc định" });
  // Claude: the "default" alias resolves to a listed model; effort has no reported default
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: [
    { value: "default", display_name: "Default (recommended)", supported_efforts: ["low", "medium"], default_effort: null, is_default: true, resolved_model: "claude-opus-5-5" },
    { value: "opus", display_name: "Opus 5.5", supported_efforts: ["low", "medium"], default_effort: null, is_default: false, resolved_model: "claude-opus-5-5" },
  ] }));
  await screen.findByRole("button", { name: "Model: Opus 5.5" });
  screen.getByRole("button", { name: "Mức suy luận: Suy luận mặc định" });
  // Codex: the default model is itself listed and carries its default effort
  await act(async () => api.emit("models-changed", { session_id: "s-wait", models: [
    { value: "small", display_name: "Small", supported_efforts: ["low", "medium"], default_effort: "medium", is_default: true },
  ] }));
  await screen.findByRole("button", { name: "Model: Small" });
  screen.getByRole("button", { name: "Mức suy luận: Trung bình" });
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
  expect(screen.queryByRole("button", { name: /^Effort:/ })).toBeNull();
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

// S-VI-19
test("menu_chips_show_an_up_down_chevron", async () => {
  setLanguage("en");
  const { container, api } = renderWithApi(<Controls />);
  await act(() => useSessions.getState().load(api));
  act(() => useSessions.getState().upsert({ ...useSessions.getState().byId["s-wait"]!, context_usage: { used_tokens: 410, max_tokens: 1000, percent: 41 } }));
  for (const kind of ["mode", "model", "effort", "context"]) {
    const chip = container.querySelector(`.cchip-${kind}`)!;
    expect(chip).toHaveAttribute("aria-haspopup", "menu");
    const chevron = chip.querySelector("svg:last-child");
    expect(chevron).toHaveAttribute("width", "12");
    expect(chevron?.querySelectorAll("path")).toHaveLength(2);
  }
  expect(toolbarCss).toMatch(/\.ctools \.cchip\s*\{[^}]*height:\s*24px/);
  expect(toolbarCss).toMatch(/\.cchip\s*\{[^}]*border-radius:\s*8px/);
  expect(toolbarCss).toMatch(/\.cchip\s*\{[^}]*background:\s*var\(--fill\)/);
});
