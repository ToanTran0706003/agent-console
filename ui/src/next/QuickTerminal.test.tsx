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

it("kills only the temporary shell when opening finishes after dismissal", async () => {
  const { api, user } = await setup();
  let finish!: () => void;
  const open = vi.spyOn(api, "hostQuickTerminal").mockImplementation(() => new Promise(resolve => {
    finish = () => resolve("temporary");
  }));
  const kill = vi.spyOn(api, "ptyKill").mockResolvedValue();
  await user.click(button("build-box"));
  await user.click(button("Quick shell"));
  await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
  fireEvent.click(button("Close shell"));
  finish();
  await waitFor(() => expect(kill).toHaveBeenCalledWith("temporary"));
  expect(kill).toHaveBeenCalledTimes(1);
});
