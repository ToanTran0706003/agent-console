import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { renderWithApi } from "../../test/render";
import { Flash } from "../../ui/flash";
import { AccountPickerDialog } from "./AccountPickerDialog";

beforeEach(() => setLanguage("en"));

const WORK = { id: "acc-work", provider: "claude", label: "Work", config_dir: "C:\\fake\\accounts\\claude-9", is_default: false } as const;

/** A fake whose Claude has a second account, "Work", logged in as someone else; Codex has one. */
function twoClaudes() {
  const api = new FakeApi();
  api.seed.accounts.push({ ...WORK });
  api.seed.auth["claude|C:\\fake\\accounts\\claude-9"] = { state: "logged_in", method: "account", email: "bob@example.com", plan: "pro" };
  return api;
}

const show = (props: Partial<Parameters<typeof AccountPickerDialog>[0]> = {}, api = twoClaudes()) => {
  const onClose = vi.fn();
  const r = renderWithApi(
    <>
      <AccountPickerDialog provider="claude" onClose={onClose} {...props} />
      <Flash />
    </>,
    api,
  );
  return { ...r, onClose };
};
const chatOf = (api: FakeApi, agent: "claude" | "codex") => api.sessions.find(s => s.agent === agent && s.mode === "chat" && s.account_id === null)!;

// S-AC-11
test("the default account of a provider: its accounts, who is logged in under each, and the one in use", async () => {
  show();
  const dialog = await screen.findByRole("dialog", { name: "Switch Claude account" });
  const group = within(dialog).getByRole("radiogroup", { name: "Accounts" });
  const radios = within(group).getAllByRole("radio");
  expect(radios.map(r => r.closest("label")!.textContent)).toEqual([
    expect.stringContaining("Claude"),
    expect.stringContaining("Work"),
  ]);
  expect(within(dialog).queryByText("Codex")).toBeNull();
  expect(radios[0]).toBeChecked();
  expect(within(group).getByText("Current")).toBeInTheDocument();
  expect(await within(group).findByText("Logged in as ada@example.com · Max")).toBeInTheDocument();
  expect(await within(group).findByText("Logged in as bob@example.com · Pro")).toBeInTheDocument();
  expect(within(dialog).getByText("New sessions use the account you pick. Sessions that are already open keep theirs.")).toBeInTheDocument();
  // what is already the default cannot be switched to
  expect(within(dialog).getByRole("button", { name: "Switch" })).toBeDisabled();
});

// S-AC-11
test("choosing another account makes it the default and says so", async () => {
  const { api, user, onClose } = show();
  const dialog = await screen.findByRole("dialog");
  await user.click(within(dialog).getByRole("radio", { name: /Work/ }));
  await user.click(within(dialog).getByRole("button", { name: "Switch" }));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  expect(api.calls).toContainEqual({ name: "accountSetDefault", args: ["acc-work"] });
  expect(api.seed.accounts.filter(a => a.provider === "claude").map(a => [a.label, a.is_default])).toEqual([["Claude", false], ["Work", true]]);
  expect(await screen.findByText("Claude: new sessions use Work")).toBeInTheDocument();
});

// S-AC-11
test("a failed switch is shown in the dialog, which stays", async () => {
  const api = twoClaudes();
  const { user, onClose } = show({}, api);
  const dialog = await screen.findByRole("dialog");
  await user.click(within(dialog).getByRole("radio", { name: /Work/ }));
  api.failNext("accountSetDefault", "database is locked");
  await user.click(within(dialog).getByRole("button", { name: "Switch" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("database is locked");
  expect(onClose).not.toHaveBeenCalled();
});

// S-AC-12
test("one session's account: the warning comes before the switch, and the switch is the session's own", async () => {
  const api = twoClaudes();
  const session = chatOf(api, "claude");
  const { user, onClose } = show({ sessionId: session.id }, api);
  await useSessions.getState().load(api);
  const dialog = await screen.findByRole("dialog", { name: "Switch account of this session" });
  // the session follows the default, so that is the account it is on
  expect(within(dialog).getByRole("radio", { name: /Claude/ })).toBeChecked();
  expect(within(dialog).getByText(/starts a new conversation on the account you pick/)).toBeInTheDocument();
  expect(within(dialog).getByText(/a conversation cannot move between accounts/)).toBeInTheDocument();
  await user.click(within(dialog).getByRole("radio", { name: /Work/ }));
  await user.click(within(dialog).getByRole("button", { name: "Switch" }));
  await waitFor(() => expect(onClose).toHaveBeenCalledTimes(1));
  expect(api.calls).toContainEqual({ name: "sessionSetAccount", args: [session.id, "acc-work"] });
  // the default is untouched: only this session moved
  expect(api.calls.some(c => c.name === "accountSetDefault")).toBe(false);
  expect(useSessions.getState().byId[session.id]!.account_id).toBe("acc-work");
});

// S-AC-12
test("a session on its own account starts on that one, and the other provider's accounts are not offered", async () => {
  const api = twoClaudes();
  const session = chatOf(api, "claude");
  session.account_id = "acc-work";
  show({ sessionId: session.id }, api);
  await useSessions.getState().load(api);
  const dialog = await screen.findByRole("dialog");
  await waitFor(() => expect(within(dialog).getByRole("radio", { name: /Work/ })).toBeChecked());
  expect(within(dialog).getAllByRole("radio")).toHaveLength(2);
});

// S-AC-11
test("a provider's chip is for its own accounts: Codex lists only Codex", async () => {
  show({ provider: "codex" });
  const dialog = await screen.findByRole("dialog", { name: "Switch Codex account" });
  expect(within(dialog).getAllByRole("radio")).toHaveLength(1);
});
