import { screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import { setLanguage } from "../../i18n";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import { Flash } from "../../ui/flash";
import { StatusBar } from "./StatusBar";

beforeEach(() => setLanguage("en"));

function twoClaudes() {
  const api = new FakeApi();
  api.seed.accounts.push({ id: "acc-work", provider: "claude", label: "Work", config_dir: "D:\\claude-work", is_default: false });
  return api;
}
const show = (api: FakeApi) =>
  renderWithApi(
    <>
      <StatusBar />
      <Flash />
    </>,
    api,
  );

// S-AC-11
test("the chip preselects an account in the dialog and waits for confirmation before changing the default", async () => {
  const api = twoClaudes();
  const { user } = show(api);
  await user.click(await screen.findByRole("button", { name: /claude 82%/i }));
  const menu = await screen.findByRole("menu", { name: "Usage" });
  expect(await within(menu).findByText("Claude account for new sessions")).toBeInTheDocument();
  const claude = within(menu).getByRole("menuitemradio", { name: "Claude" });
  const work = within(menu).getByRole("menuitemradio", { name: "Work" });
  expect(claude).toHaveAttribute("aria-checked", "true");
  expect(work).toHaveAttribute("aria-checked", "false");
  await user.click(work);
  const dialog = await screen.findByRole("dialog", { name: "Switch Claude account" });
  expect(within(dialog).getByText("New sessions use the account you pick. Sessions that are already open keep theirs.")).toBeInTheDocument();
  expect(within(dialog).getByRole("radio", { name: /Work/ })).toBeChecked();
  expect(api.calls.some(c => c.name === "accountSetDefault")).toBe(false);
  await user.click(within(dialog).getByRole("button", { name: "Switch" }));
  await waitFor(() => expect(api.calls).toContainEqual({ name: "accountSetDefault", args: ["acc-work"] }));
  expect(await screen.findByText("Claude: new sessions use Work")).toBeInTheDocument();
  expect(screen.queryByRole("menu")).toBeNull();
  expect(api.seed.accounts.find(a => a.id === "acc-work")!.is_default).toBe(true);
});

// S-AC-11
test("the account that is the default already is not set again", async () => {
  const api = twoClaudes();
  const { user } = show(api);
  await user.click(await screen.findByRole("button", { name: /claude 82%/i }));
  await user.click(await screen.findByRole("menuitemradio", { name: "Claude" }));
  expect(api.calls.some(c => c.name === "accountSetDefault")).toBe(false);
});

// S-AC-11
test("a provider with one account has no list to choose from, and the other provider's accounts are not in it", async () => {
  const { user } = show(twoClaudes());
  await user.click(await screen.findByRole("button", { name: /codex 16%/i }));
  const menu = await screen.findByRole("menu", { name: "Usage" });
  await within(menu).findByText("Codex · 7-day");
  expect(within(menu).queryByRole("menuitemradio")).toBeNull();
  expect(within(menu).queryByText("Codex account for new sessions")).toBeNull();
});

// S-AC-11
test("a switch that fails stays in the dialog and does not change the default", async () => {
  const api = twoClaudes();
  const { user } = show(api);
  await user.click(await screen.findByRole("button", { name: /claude 82%/i }));
  api.failNext("accountSetDefault", "database is locked");
  await user.click(await screen.findByRole("menuitemradio", { name: "Work" }));
  const dialog = await screen.findByRole("dialog");
  await user.click(within(dialog).getByRole("button", { name: "Switch" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("database is locked");
  expect(api.seed.accounts.find(a => a.id === "acc-work")!.is_default).toBe(false);
});

// S-AC-11
test("cancelling the chip's account dialog keeps the default", async () => {
  const api = twoClaudes();
  const { user } = show(api);
  await user.click(await screen.findByRole("button", { name: /claude 82%/i }));
  await user.click(await screen.findByRole("menuitemradio", { name: "Work" }));
  const dialog = await screen.findByRole("dialog");
  await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(api.calls.some(c => c.name === "accountSetDefault")).toBe(false);
});
