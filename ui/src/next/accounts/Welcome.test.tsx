import { screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { renderWithApi } from "../../test/render";
import App from "../App";
import { seeded } from "./fixture";

it("shows first-run checks and persists skip only after a successful save", async () => {
  const api = seeded();
  api.seed.settings.onboarding_done = false;
  const save = vi.spyOn(api, "settingsSet").mockRejectedValueOnce(new Error("offline"));
  const { user } = renderWithApi(<App />, api);
  expect(await screen.findByText("Rescan")).toBeVisible();
  expect(api.calls.some(c => c.name === "accountsScan")).toBe(true);
  await user.click(await screen.findByText("Skip for now"));
  expect(await screen.findByRole("alert")).toBeVisible();
  await user.click(screen.getByText("Skip for now"));
  expect(save).toHaveBeenCalledWith({ onboarding_done: true });
  expect(screen.queryByRole("dialog")).toBeNull();
});
