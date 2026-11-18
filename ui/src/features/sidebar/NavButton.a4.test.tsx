import { screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { renderWithApi } from "../../test/render";

// UI_AUDIT_2 A4: with the sidebar open, "Xem song song" already shows its label; its tooltip only covered the view beside it
test("an expanded sidebar nav button has no tooltip that repeats its visible label", async () => {
  renderWithApi(<App />, new FakeApi());
  const split = await screen.findByRole("button", { name: "Xem song song" });
  await waitFor(() => expect(document.querySelectorAll(".nprow").length).toBeGreaterThan(0));
  expect(split.parentElement).not.toHaveClass("tooltip-trigger");
});
