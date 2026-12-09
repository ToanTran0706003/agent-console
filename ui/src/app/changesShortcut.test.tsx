// Ctrl Shift G opens the Details pane on its Changes tab, as the reference app's Mod+Shift+G opens Source Control (user decision 17/11/2026).
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { useOverlayStore } from "../ui/overlay";
import { useSessions } from "../state/sessions";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";

async function ready() {
  const r = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  return r;
}
const press = (init: KeyboardEventInit = {}) => fireEvent.keyDown(window, { key: "G", ctrlKey: true, shiftKey: true, ...init });

// S-GL-4, S-DT-2
test("Ctrl Shift G opens the Details pane on the Changes tab for the open session", async () => {
  await ready();
  await act(async () => useUi.getState().openSession("s-run"));
  expect(screen.queryByRole("complementary")).toBeNull();
  press();
  expect(await screen.findByRole("complementary", { name: "Chi tiết phiên" })).toBeInTheDocument();
  expect(screen.getByRole("tab", { name: /^Thay đổi/ })).toHaveAttribute("aria-selected", "true");
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "changes" });
  expect(await screen.findByRole("group", { name: /staged|đã stage/i })).toBeInTheDocument(); // s-run has changes in the seed
});

// S-GL-4, S-DT-2
test("it moves an already open pane from the Details tab to Changes, and pressing it again changes nothing", async () => {
  await ready();
  await act(async () => useUi.getState().openSession("s-run"));
  act(() => { useUi.getState().setDetailsTab("details"); useUi.getState().setDetailsOpen(true); });
  expect(screen.getByRole("tab", { name: "Chi tiết" })).toHaveAttribute("aria-selected", "true");
  press();
  expect(screen.getByRole("tab", { name: /^Thay đổi/ })).toHaveAttribute("aria-selected", "true");
  press();
  expect(screen.getByRole("complementary")).toBeInTheDocument();
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "changes" });
});

// S-GL-4
test("it works while a text box has the cursor, like the other chords", async () => {
  await ready();
  await act(async () => useUi.getState().openSession("s-wait"));
  const box = await screen.findByRole("textbox", { name: /nhắn/i });
  box.focus();
  press();
  expect(useUi.getState().detailsOpen).toBe(true);
});

// S-GL-4
test("it does nothing without an open session, outside the chat view, with a dialog open, or without Shift", async () => {
  await ready();
  press();
  expect(useUi.getState().detailsOpen).toBe(false); // nothing is open
  await act(async () => useUi.getState().openSession("s-run"));
  press({ shiftKey: false }); // Ctrl G alone is not it
  expect(useUi.getState().detailsOpen).toBe(false);
  act(() => useOverlayStore.getState().openOverlay("x"));
  press();
  expect(useUi.getState().detailsOpen).toBe(false);
  act(() => useOverlayStore.getState().closeOverlay("x"));
  act(() => useUi.getState().setView("grid"));
  press();
  expect(useUi.getState().detailsOpen).toBe(false);
});
