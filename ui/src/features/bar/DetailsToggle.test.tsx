import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, test } from "vitest";
import App from "../../app/App";
import { setLanguage } from "../../i18n";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { mkSession } from "../../test/factories";
import { renderWithApi } from "../../test/render";
import { ChatHeader } from "../chat/ChatHeader";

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
test("details_toggle_sits_between_the_command_pill_and_the_window_controls", async () => {
  const { banner } = await shell(true);
  const command = within(banner).getByRole("button", { name: /Lệnh/ });
  const toggle = within(banner).getByRole("button", { name: "Chi tiết" });
  const trigger = toggle.closest(".tooltip-trigger");
  expect(trigger).not.toBeNull();
  expect(command.closest(".tooltip-trigger")!.nextElementSibling).toBe(trigger);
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

// S-CH-1
test("chat_header_has_no_details_button", () => {
  renderWithApi(<ChatHeader session={mkSession({ state: "working", worktree: null })} />);
  expect(screen.queryByRole("button", { name: "Chi tiết" })).toBeNull();
  expect(screen.getByRole("button", { name: "Cho ngủ" })).toBeInTheDocument();
});
