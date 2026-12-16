import { screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { t } from "../../i18n";
import { useAccounts } from "../../state/accounts";
import { openAccounts } from "./fixture";

it("reviews before stopping and sends only explicitly chosen sessions once", async () => {
  const { api, user } = await openAccounts();
  const first = api.seed.sessions.find(s => s.agent === "claude" && s.host_id === "local")!;
  api.resumableAccounts.add(first.id);
  const other = structuredClone(api.seed.sessions.filter(s => s.agent !== "claude"));
  await user.click(screen.getByText("Switch"));
  expect(useAccounts.getState().list[0]?.is_default).toBe(false);
  await user.click(screen.getByText("Stop and switch"));
  expect(useAccounts.getState().list[0]?.is_default).toBe(true);
  const dialog = within(screen.getByRole("dialog", { name: "Reopen sessions" }));
  const choice = dialog.getByRole("checkbox", { name: /Resume conversation/ });
  expect(choice).not.toBeChecked();
  await user.click(choice);
  await user.click(dialog.getByText("Reopen selected"));
  expect(api.calls.filter(c => c.name === "accountSwitchAnswer").map(c => c.args)).toEqual([[expect.any(String), [first.id], false]]);
  expect(api.seed.sessions.filter(s => s.agent !== "claude")).toEqual(other);
});

it("keeps selection on stop failure, asks again and cancels without reopening", async () => {
  const { api, user } = await openAccounts();
  api.seed.sessions.forEach(s => api.accountStopFailures.add(s.id));
  await user.click(screen.getByText("Switch"));
  await user.click(screen.getByText("Stop and switch"));
  expect(await screen.findByText("Review again")).toBeVisible();
  expect(useAccounts.getState().list[0]?.is_default).toBe(false);
  await user.click(screen.getByText("Review again"));
  await user.keyboard("{Escape}");
  expect(api.calls.filter(c => c.name === "accountSwitchConfirm").map(c => c.args[1])).toEqual([true, false]);
  expect(api.calls.some(c => c.name === "accountSwitchAnswer")).toBe(false);
});

it("a changed session invalidates review and a fresh review can leave everything stopped", async () => {
  const { api, user } = await openAccounts();
  await user.click(screen.getByText("Switch"));
  const affected = api.seed.sessions.find(s => s.host_id === "local" && s.agent === "claude")!;
  api.seed.sessions.push(Object.assign({}, affected, { id: "extra", title: "Extra" }));
  await user.click(screen.getByText("Stop and switch"));
  expect(useAccounts.getState().list[0]?.is_default).toBe(false);
  await user.click(screen.getByText("Review again"));
  expect(screen.getByText("Extra")).toBeVisible();
  await user.click(screen.getByText("Stop and switch"));
  expect(screen.getAllByText("Start a new conversation").length).toBeGreaterThan(0);
  await user.keyboard("{Escape}");
  expect(api.calls.filter(c => c.name === "accountSwitchAnswer").map(c => c.args[1])).toEqual([[]]);
});

it("shows the local team refusal without changing selection", async () => {
  const { api, user } = await openAccounts();
  vi.spyOn(api, "accountSelect").mockRejectedValueOnce(new Error("[conflict] Stop the affected team before switching accounts."));
  await user.click(screen.getByText("Switch"));
  expect(screen.getByRole("alert")).toHaveTextContent("Stop the affected team before switching accounts.");
  expect(useAccounts.getState().list[0]?.is_default).toBe(false);
});

it("a failed refresh never resubmits the switch and dismissing answers once", async () => {
  const { api, user } = await openAccounts();
  await user.click(screen.getByText("Switch"));
  vi.spyOn(api, "accountsList").mockRejectedValueOnce(new Error("offline"));
  await user.click(screen.getByText("Stop and switch"));
  expect(await screen.findByText("Could not load provider accounts.")).toBeVisible();
  await user.keyboard("{Escape}");
  expect(api.calls.filter(c => c.name === "accountSwitchConfirm")).toHaveLength(1);
  expect(api.calls.filter(c => c.name === "accountSwitchAnswer").map(c => c.args[1])).toEqual([[]]);
  expect(useAccounts.getState().list[0]?.is_default).toBe(true);
});

it("shows both identities and the session's provider, full title, project and live state", async () => {
  const { api, user } = await openAccounts();
  const session = api.seed.sessions.find(s => s.agent === "claude" && s.host_id === "local")!;
  const project = api.seed.projects.find(p => p.id === session.project_id)!;
  await user.click(screen.getByText("Switch"));
  const review = within(screen.getByRole("dialog", { name: "Review account switch" }));
  expect(review.getByText("System default → Work")).toBeVisible();
  const row = within(review.getByTitle(session.title).closest("label")!);
  expect(row.getByRole("img", { name: "Claude" })).toBeVisible();
  expect(row.getByText(project.name)).toBeVisible();
  expect(row.getByText(t("state." + session.state)).querySelector(".indicator")).toHaveAttribute("data-state", session.state);
});
