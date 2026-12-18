import { fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../test/render";
import { previewFake } from "../ipc/preview";
import App from "./App";

const button = (name: string) => screen.getByRole("button", { name });
async function setup() {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await screen.findByRole("navigation", { name: "Destinations" });
  await view.user.keyboard("{Control>}k{/Control}machines{Enter}");
  await screen.findByRole("dialog", { name: "Machines" });
  return view;
}

it("uses selected host sign-in only and drops a late response", async () => {
  const { api, user } = await setup();
  await user.click(button("build-box"));
  const check = vi.spyOn(api, "hostPreflight");
  for (const state of [true, false, null]) {
    check.mockResolvedValueOnce(Object.assign({}, api.seed.hostPreflight, { claude: "1", codex: null, signed_in: { claude: state, codex: true } }));
    await user.click(button("Refresh readiness"));
    expect(check).toHaveBeenCalledWith("ssh:build-box");
    expect(screen.getByText(state === null ? "Sign-in unknown" : state ? "Signed in" : "Sign in here")).toBeVisible();
    expect(screen.getByText("CLI missing")).toBeVisible();
  }
  for (const state of [true, false, null]) {
    check.mockResolvedValueOnce(Object.assign({}, api.seed.hostPreflight, { claude: null, codex: "1", signed_in: { claude: true, codex: state } }));
    await user.click(button("Refresh readiness"));
    expect(screen.getByText(state === null ? "Sign-in unknown" : state ? "Signed in" : "Sign in here")).toBeVisible();
    expect(screen.getByText("CLI missing")).toBeVisible();
  }
  let done!: () => void;
  check.mockImplementationOnce(() => new Promise(resolve => { done = () => resolve(api.seed.hostPreflight); }));
  await user.click(button("Refresh readiness"));
  fireEvent.click(button("Add SSH host"));
  done();
  await waitFor(() => expect(screen.queryByText("Signed in")).toBeNull());
});
