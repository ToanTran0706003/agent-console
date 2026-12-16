import { screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { renderWithApi } from "../test/render";
import { previewFake } from "../ipc/preview";
import App from "./App";

const button = (name: string) => screen.getByRole("button", { name });
async function setup() {
  const api = previewFake("machines");
  api.seed.settings.language = "en";
  const view = renderWithApi(<App />, api);
  await view.user.click(await screen.findByRole("button", { name: "Machines" }));
  return view;
}

it("opens direct enrollment without connecting or requesting a secret", async () => {
  const { api, user } = await setup();
  await user.click(button("Add SSH host"));
  expect(screen.getByLabelText("Port")).toHaveValue("22");
  expect(document.querySelector("input[type=password]")).toBeNull();
  expect(api.calls.some(c => c.name === "sshCheckStart")).toBe(false);
  await user.keyboard("{Escape}");
  expect(button("Add SSH host")).toBeVisible();
});


it("edits the selected host and requires explicit removal", async () => {
  const { user, api } = await setup();
  await user.click(button("build-box"));
  const root = screen.getByLabelText("Work folder");
  await user.clear(root);
  await user.type(root,"/srv/tree");
  await user.click(button("Save changes"));
  expect(api.seed.hosts.find(h => h.name === "build-box")?.work_root).toBe("/srv/tree");
  await user.click(button("Remove host"));
  expect(button("Cancel")).toHaveFocus();
  await user.click(button("Cancel"));
  expect(api.calls.some(c => c.name === "hostRemove")).toBe(false);
  await user.click(button("Remove host"));
  await user.click(button("Remove host"));
  expect(screen.queryByRole("button", { name: "build-box" })).toBeNull();
});
