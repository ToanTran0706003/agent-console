import { act, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useAccounts } from "../../state/accounts";
import { openAccounts, seeded } from "./fixture";

it("adds an isolated account only after verified login and clears the masked code", async () => {
  const { api, user } = await openAccounts();
  await user.click(screen.getAllByText("Add account")[0]!);
  const input = screen.getByLabelText("Sign-in code");
  expect(input).toHaveAttribute("type", "password");
  expect(document.body.textContent).not.toContain("oauth");
  await user.type(input, "sample{Enter}");
  expect(input).toHaveValue("");
  expect(api.calls.filter(c => c.name === "accountLoginCode")).toHaveLength(1);
  act(() => api.finishLogin({ as: { state: "logged_in", email: "Second", method: "account", plan: null } }));
  expect(await screen.findByText("Second")).toBeVisible();
});

it("cancels Codex, ignores a late result and leaves Claude intact", async () => {
  const { api, user } = await openAccounts();
  await user.click(screen.getAllByText("Add account")[1]!);
  expect(screen.queryByLabelText("Sign-in code")).toBeNull();
  const id = useAccounts.getState().pending.codex!.requestId;
  await user.keyboard("{Escape}");
  expect(api.calls.find(c => c.name === "accountLoginCancel")?.args).toEqual([id]);
  expect(() => api.finishLogin({ id })).toThrow("no sign-in is open");
  expect(useAccounts.getState().pending).toEqual({});
  expect(screen.getByText("Work")).toBeVisible();
});

it.each([
  ["[timeout] expired", "Sign-in expired"],
  ["[reauth_other_account] wrong", "Different account"],
  ["[claude_account_exists] duplicate", "Already added"],
  ["[invalid] missing email", "Could not verify"],
])("keeps the original identity on %s", async (error, message) => {
  const api = seeded();
  vi.spyOn(api, "accountLogin").mockRejectedValueOnce(new Error(error));
  const { user } = await openAccounts(api);
  await user.click(screen.getByText("Sign in again"));
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(message));
  expect(screen.getByText("Work")).toBeVisible();
});
