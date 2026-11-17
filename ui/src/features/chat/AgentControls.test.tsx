import { act, screen, within } from "@testing-library/react";
import { afterEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { wireStores } from "../../state/wire";
import { renderWithApi } from "../../test/render";
import { ComposerToolbar } from "./ComposerToolbar";
import { PermissionCard } from "./PermissionCard";

let off: (() => void) | undefined;
afterEach(() => { off?.(); off = undefined; });

// S-MD-1
test("the toolbar shows saved model and effort before an agent offers its catalog", async () => {
  setLanguage("en");
  const api = new FakeApi();
  Object.assign(api.sessions.find(s => s.id === "s-wait")!, { model: "saved-model", effort: "high" });
  renderWithApi(<ComposerToolbar sessionId="s-wait" />, api);
  await act(() => useSessions.getState().load(api));
  expect(screen.getByRole("button", { name: "Model: saved-model" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Effort: high" })).toBeInTheDocument();
});

// S-PM-4
test("the existing permission card offers always allow only when supplied", async () => {
  setLanguage("en");
  const { user, api } = renderWithApi(<PermissionCard sessionId="s-perm" request={{ seq: 1, at: new Date().toISOString(), event: {
    type: "permission_requested", request_id: "p", tool: "Write", input: {}, reason: null,
    deadline: new Date(Date.now() + 60000).toISOString(), ...{ choices: [{ type: "allow_always" }] },
  } }} />);
  await user.click(screen.getByRole("button", { name: "Always allow" }));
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
  const { user } = renderWithApi(<ComposerToolbar sessionId="s-wait" />, api);
  off = wireStores(api);
  await act(() => useSessions.getState().load(api));
  await screen.findByRole("button", { name: "Model: Fast" });
  await user.click(screen.getByRole("button", { name: "Effort: medium" }));
  expect(within(screen.getByRole("menu", { name: "Effort" })).getAllByRole("menuitemradio").map(e => e.textContent)).toEqual(["Default", "low", "medium"]);
  await user.keyboard("{Escape}");
  await user.click(screen.getByRole("button", { name: "Model: Fast" }));
  await user.click(screen.getByRole("menuitemradio", { name: "Deep" }));
  expect(api.calls.filter(c => c.name === "sessionSetModelSettings").at(-1)?.args).toEqual(["s-wait", "deep", null]);
  await screen.findByRole("button", { name: "Effort: Default" });
  await user.click(screen.getByRole("button", { name: "Effort: Default" }));
  expect(within(screen.getByRole("menu", { name: "Effort" })).getAllByRole("menuitemradio").map(e => e.textContent)).toEqual(["Default", "high"]);
  await user.click(screen.getByRole("menuitemradio", { name: "high" }));
  await screen.findByRole("button", { name: "Effort: high" });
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
  const { user } = renderWithApi(<ComposerToolbar sessionId="s-wait" />, api);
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
  const { user } = renderWithApi(<ComposerToolbar sessionId="s-wait" />, api);
  await act(() => useSessions.getState().load(api));
  const chip = screen.getByRole("button", { name: "Context: 80%" });
  expect(chip).toHaveClass("context-warning");
  expect(chip.getAttribute("title")).toContain("160000 / 200000");
  expect(chip.getAttribute("title")).toContain("$0.25 (estimated)");
  await user.click(chip);
  await user.click(within(screen.getByRole("menu", { name: "Context" })).getByRole("menuitem", { name: "Compact now" }));
  expect(api.calls.filter(c => c.name === "sessionCompact")).toHaveLength(1);
});
