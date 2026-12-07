import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import App from "../../app/App";
import { setLanguage } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { DetailsToggle } from "./DetailsToggle";

beforeEach(() => setLanguage("vi"));

async function shell(openSession = false) {
  const result = renderWithApi(<App />);
  const banner = await screen.findByRole("banner");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  if (openSession) {
    await act(async () => useUi.getState().openSession("s-run"));
  }
  return { ...result, banner };
}

// S-SH-1
test("details_toggle_sits_between_the_drag_space_and_the_window_controls", async () => {
  const { banner } = await shell(true);
  const toggle = within(banner).getByRole("button", { name: "Chi tiết" });
  const trigger = toggle.closest(".tooltip-trigger");
  expect(trigger).not.toBeNull();
  expect(banner.querySelector(".tb-fill")!.nextElementSibling).toBe(trigger);
  expect(trigger!.nextElementSibling).toBe(banner.querySelector(".winctl"));
  expect(toggle.querySelector("svg")).not.toBeNull();
  expect(toggle.textContent).toBe("");
});

// S-SH-1, S-DT-2
test("details_toggle_opens_and_collapses_the_pane", async () => {
  const { banner, user } = await shell(true);
  const toggle = within(banner).getByRole("button", { name: "Chi tiết" });
  expect(toggle).toBeEnabled();
  expect(toggle).toHaveAttribute("aria-pressed", "false");
  expect(screen.queryByRole("complementary", { name: "Chi tiết phiên" })).toBeNull();
  await user.click(toggle);
  expect(useUi.getState().detailsOpen).toBe(true);
  expect(toggle).toHaveAttribute("aria-pressed", "true");
  expect(toggle).toHaveAttribute("aria-controls", "session-details");
  expect(await screen.findByRole("complementary", { name: "Chi tiết phiên" })).toBeInTheDocument();
  await user.click(toggle);
  expect(useUi.getState().detailsOpen).toBe(false);
  expect(toggle).toHaveAttribute("aria-pressed", "false");
  expect(screen.queryByRole("complementary", { name: "Chi tiết phiên" })).toBeNull();
});

// S-SH-1, S-DT-2
test("details_toggle_is_disabled_without_an_open_chat_session", async () => {
  const { banner } = await shell(true);
  const toggle = within(banner).getByRole("button", { name: "Chi tiết" });
  for (const state of [
    { view: "chat" as const, currentSessionId: null },
    { view: "chat" as const, currentSessionId: "missing-session" },
    { view: "grid" as const, currentSessionId: "s-run" },
    { view: "db" as const, currentSessionId: "s-run" },
  ]) {
    act(() => useUi.setState({ ...state, detailsOpen: true }));
    expect(within(banner).getByRole("button", { name: "Chi tiết" })).toBe(toggle);
    expect(toggle).toBeDisabled();
    expect(toggle).toHaveAttribute("aria-pressed", "false");
    expect(screen.queryByRole("complementary", { name: "Chi tiết phiên" })).toBeNull();
    fireEvent.click(toggle);
    expect(useUi.getState().detailsOpen).toBe(true);
  }
  act(() => useUi.setState({ view: "chat", currentSessionId: "s-run" }));
  expect(toggle).toBeEnabled();
  expect(toggle).toHaveAttribute("aria-pressed", "true");
  expect(await screen.findByRole("complementary", { name: "Chi tiết phiên" })).toBeInTheDocument();
});

// S-VI-10, S-DT-2: the title-bar toggle opens Changes and preserves a picked tab (moved from the session header's tests, M22-T01n).
test("details_opens_on_changes_and_preserves_a_picked_tab", async () => {
  const session = mkSession();
  const { user } = renderWithApi(<DetailsToggle />);
  act(() => { useSessions.getState().upsert(session); useUi.getState().openSession(session.id); });
  await user.click(screen.getByRole("button", { name: "Chi tiết" }));
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "changes" });
  act(() => useUi.getState().setDetailsTab("files"));
  await user.click(screen.getByRole("button", { name: "Chi tiết" }));
  await user.click(screen.getByRole("button", { name: "Chi tiết" }));
  expect(useUi.getState()).toMatchObject({ detailsOpen: true, detailsTab: "files" });
});
