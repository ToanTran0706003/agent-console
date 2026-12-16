import { screen } from "@testing-library/react";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";
import App from "../App";

export function seeded() {
  const api = new FakeApi();
  api.seed.settings.language = "en";
  api.seed.accounts = [{ id: "a", provider: "claude", label: "Work", config_dir: "isolated", is_default: false }];
  api.seed.auth["claude|isolated"] = { state: "logged_in", email: "Work", method: "account", plan: null };
  return api;
}

export async function openAccounts(api = seeded(), loaded = true) {
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Accounts" }));
  await view.user.click(screen.getByRole("menuitem", { name: "Accounts" }));
  if (loaded) await screen.findByText("Work");
  return view;
}
