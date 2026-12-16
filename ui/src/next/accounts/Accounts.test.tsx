import { screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useAccounts } from "../../state/accounts";
import { openAccounts, seeded } from "./fixture";

it("separates local providers, warns without values and selects the system default", async () => {
  const api = seeded();
  api.seed.sessions = [];
  api.envWarning = ["ANTHROPIC_API_KEY"];
  const { user } = await openAccounts(api);
  expect(screen.getByText(/ANTHROPIC_API_KEY/)).toBeVisible();
  expect(screen.getByText(/remote/i)).toBeVisible();
  const claude = within(screen.getByRole("region", { name: "Claude accounts" }));
  await user.click(claude.getByRole("button", { name: "Switch" }));
  expect(useAccounts.getState().list[0]?.is_default).toBe(true);
  await user.click(claude.getByRole("button", { name: "Switch" }));
  expect(api.calls.filter(c => c.name === "accountSelect").map(c => c.args)).toEqual([["claude", "a"], ["claude", null]]);
});

it("confirms removal with a safe default and keeps the account on launch conflict", async () => {
  const api = seeded();
  const remove = vi.spyOn(api, "accountRemove").mockRejectedValueOnce(new Error("[account_removing] busy"));
  const { user } = await openAccounts(api);
  await user.click(screen.getByRole("button", { name: "Remove" }));
  const dialog = within(screen.getByRole("alertdialog"));
  expect(dialog.getByText("Cancel")).toHaveFocus();
  await user.click(dialog.getByText("Remove"));
  expect(remove).toHaveBeenCalledWith("a");
  expect(await dialog.findByRole("alert")).toBeVisible();
  await user.click(dialog.getByText("Remove"));
  expect(useAccounts.getState().list).toEqual([]);
});

it("retries an offline list without displaying the transport detail", async () => {
  const api = seeded();
  vi.spyOn(api, "accountsList").mockRejectedValueOnce(new Error("private-detail"));
  const { user } = await openAccounts(api, false);
  expect(await screen.findByText("Could not load provider accounts.")).toBeVisible();
  expect(screen.queryByText(/private-detail/)).toBeNull();
  await user.click(screen.getByText("Retry"));
  expect(await screen.findByText("Work")).toBeVisible();
});

it("links local accounts through the store and refreshes the list", async () => {
  const { user, api } = await openAccounts();
  expect(api.calls.filter(c => c.name === "syncOrcaAccounts")).toHaveLength(1);
  await user.click(screen.getByRole("checkbox"));
  expect(api.seed.settings.orca_import_enabled).toBe(false);
  expect(api.calls.some(c => c.name === "syncOrcaAccounts")).toBe(true);
});

it("discards a list result that arrives after closing", async () => {
  const api = seeded();
  let resolve!: (value: typeof api.seed.accounts) => void;
  vi.spyOn(api, "accountsList").mockImplementationOnce(() => new Promise(done => { resolve = done; }));
  const { user } = await openAccounts(api, false);
  await user.keyboard("{Escape}");
  resolve(api.seed.accounts);
  await Promise.resolve();
  expect(useAccounts.getState().list).toEqual([]);
});

it("opens provider sign-in once through the palette and cancels on unmount", async () => {
  const { user, api, unmount } = await openAccounts();
  await user.keyboard("{Escape}{Control>}k{/Control}add account");
  await user.click(await screen.findByRole("option", { name: /Add account.*Codex/ }));
  await screen.findByText("Cancel sign-in");
  expect(api.calls.filter(c => c.name === "accountLogin").map(c => c.args[0])).toEqual(["codex"]);
  unmount();
  expect(api.calls.filter(c => c.name === "accountLoginCancel")).toHaveLength(1);
});

it("uses the local computer label and the same sign-in action for both providers", async () => {
  const api = seeded();
  api.seed.auth["claude|"]!.email = null;
  api.seed.accounts.push({ id: "b", provider: "codex", label: "Other", config_dir: "second", is_default: false });
  await openAccounts(api);
  expect(screen.getByText("This computer")).toBeVisible();
  expect(screen.getAllByRole("button", { name: "Sign in again" })).toHaveLength(2);
  const footer = within(screen.getByRole("checkbox").closest(".account-line")!);
  expect(footer.getByText("Check again").parentElement).toBe(footer.getByText("Run setup again").parentElement);
});

it("focuses Close instead of the frame while account controls load", async () => {
  const api = seeded();
  vi.spyOn(api, "accountsList").mockImplementationOnce(() => new Promise(() => {}));
  await openAccounts(api, false);
  expect(within(screen.getByRole("dialog")).getByRole("button", { name: "Close" })).toHaveFocus();
});

it("rescans local sign-ins and can use System default in place", async () => {
  const api = seeded();
  api.seed.sessions = [];
  api.seed.accounts[0]!.is_default = true;
  api.seed.auth["claude|"] = { state: "logged_in", method: "account", email: "Local", plan: null };
  const { user } = await openAccounts(api);
  await user.click(await screen.findByRole("button", { name: "Rescan" }));
  expect(api.calls.filter(c => c.name === "accountsScan")).toHaveLength(2);
  await user.click(screen.getByRole("button", { name: "Use this account" }));
  expect(api.calls.some(c => c.name === "accountSelect" && c.args[1] === null)).toBe(true);
});


it("offers an empty state, hides transport details and retries the scan", async () => {
  const api = seeded();
  api.scanRows = [];
  vi.spyOn(api, "accountsScan").mockRejectedValueOnce(new Error("fixture-private"));
  const { user } = await openAccounts(api);
  expect(screen.getByText("Could not check sign-in. Try again.")).toBeVisible();
  expect(screen.queryByText(/fixture-private/)).toBeNull();
  await user.click(screen.getByText("Rescan"));
  expect(await screen.findByText(/No sign-ins found/)).toBeVisible();
  expect(screen.getAllByText("Add account")).toHaveLength(2);
});

it("uses a linked sign-in exactly once and keeps API key rows informational", async () => {
  const api = seeded();
  api.seed.sessions = [];
  api.scanRows = [
    { provider: "codex", source: "orca", reference: "profile", added: false, folder: null, problem: null,
      status: { state: "logged_in", email: "Sandbox", method: "account", plan: null, organization: "Team" } },
    { provider: "codex", source: "environment", reference: "OPENAI_API_KEY", added: false, folder: null, problem: null,
      status: { state: "unknown", email: null, method: null, plan: null } },
  ];
  const { user } = await openAccounts(api);
  expect(screen.getByText(/Sandbox · Team/)).toBeVisible();
  expect(screen.getByText(/OPENAI_API_KEY/)).toBeVisible();
  await user.click(screen.getByText("Use this account"));
  expect(await screen.findByText("Added")).toBeVisible();
  expect(api.calls.filter(c => c.name === "accountUseScanned").map(c => c.args)).toEqual([["codex", "profile"]]);
});

it("reports distinct missing and timed out checks plus the effective folder", async () => {
  const api = seeded();
  api.scanRows = (["claude","codex"] as const).map(provider => ({
    provider, source: "system_default", reference: provider === "codex" ? "CODEX_HOME" : null, folder: "fixture",
    added: false, problem: provider === "claude" ? "missing_cli" : "timeout",
    status: { state: "unknown", email: null, method: null, plan: null },
  }));
  await openAccounts(api);
  expect(screen.getByText(/CLI not installed/)).toBeVisible();
  expect(screen.getByText(/check timed out/)).toBeVisible();
  expect(screen.queryByText(/No sign-ins found/)).toBeNull();
  expect(screen.getByText(/CODEX_HOME · fixture/)).toBeVisible();
});
