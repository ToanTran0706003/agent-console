import { screen } from "@testing-library/react";
import { beforeEach, expect, it } from "vitest";
import { setLanguage } from "../../i18n";
import { renderWithApi } from "../../test/render";
import { SettingsPage } from "../../next/Settings";

beforeEach(() => setLanguage("en"));

const values = (select: HTMLElement) => [...(select as HTMLSelectElement).options].map(o => o.value);

// S-PM-3
it("Agents: each agent has the mode its new sessions start in, Ask unless changed, and Codex has no plan mode", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  const claude = await screen.findByLabelText("Claude Code permission mode");
  const codex = screen.getByLabelText("Codex permission mode");
  expect(claude).toHaveValue("ask");
  expect(codex).toHaveValue("ask");
  expect(values(claude)).toEqual(["ask", "accept_edits", "plan", "bypass"]);
  expect(values(codex)).toEqual(["ask", "accept_edits", "bypass"]);
  await user.selectOptions(claude, "plan");
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ claude_defaults: { permission_mode: "plan" } }] });
  expect(codex).toHaveValue("ask");
  expect(api.calls.filter(c => c.name === "settingsSet")).toHaveLength(1);
});

// S-PM-2, S-PM-3
it("Agents: bypass as a default is confirmed in the page and saved only then", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  const codex = await screen.findByLabelText("Codex permission mode");
  await user.selectOptions(codex, "bypass");
  expect(screen.getByRole("alert")).toHaveTextContent("New Codex sessions will edit files and run commands without asking. Confirm?");
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);
  expect(codex).toHaveValue("ask");

  await user.click(screen.getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("alert")).toBeNull();
  expect(api.calls.some(c => c.name === "settingsSet")).toBe(false);

  await user.selectOptions(codex, "bypass");
  await user.click(screen.getByRole("button", { name: "Yes, bypass permission checks" }));
  expect(api.calls).toContainEqual({ name: "settingsSet", args: [{ codex_defaults: { permission_mode: "bypass" } }] });
  expect(await screen.findByLabelText("Codex permission mode")).toHaveValue("bypass");
  expect(screen.queryByRole("alert")).toBeNull();
});

// S-PM-3
it("Agents: leaving bypass as a default is one step", async () => {
  const { api, user } = renderWithApi(<SettingsPage initialSection="agents" />);
  const claude = await screen.findByLabelText("Claude Code permission mode");
  await user.selectOptions(claude, "bypass");
  await user.click(screen.getByRole("button", { name: "Yes, bypass permission checks" }));
  await user.selectOptions(await screen.findByLabelText("Claude Code permission mode"), "ask");
  expect(api.calls.filter(c => c.name === "settingsSet").at(-1)).toEqual({ name: "settingsSet", args: [{ claude_defaults: { permission_mode: "ask" } }] });
});

// S-PM-3
it("the modes of the agents are searchable settings", async () => {
  const { user } = renderWithApi(<SettingsPage />);
  await user.type(screen.getByRole("combobox", { name: "Search settings" }), "permission mode");
  await user.keyboard("{Enter}");
  expect(await screen.findByLabelText("Claude Code permission mode")).toBeInTheDocument();
  expect(screen.getByLabelText("Codex permission mode")).toBeInTheDocument();
});
