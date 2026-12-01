import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import App from "../../app/App";
import { FakeApi } from "../../ipc/fake";
import { useSessions } from "../../state/sessions";
import { useUi } from "../../state/ui";
import { renderWithApi } from "../../test/render";

// S-GL-4, S-SH-5: back and forward are rows of Settings › Phím tắt, unbound by default, and a binding works at once
test("settings_lists_the_nav_rows_unbound_and_a_binding_works", async () => {
  const api = new FakeApi();
  api.seed.settings.shortcuts = { bindings: { "nav-back": ["Ctrl+Alt+ArrowLeft"] }, terminal_policy: "app_first" };
  renderWithApi(<App />, api);
  await screen.findByRole("navigation");
  await waitFor(() => expect(useSessions.getState().loaded).toBe(true));
  act(() => { useUi.getState().openSession("s-a1"); useUi.getState().openSession("s-run"); });
  fireEvent.keyDown(window, { key: "ArrowLeft", code: "ArrowLeft", ctrlKey: true, altKey: true });
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  // the forward row has no key: nothing moves until one is given
  fireEvent.keyDown(window, { key: "ArrowRight", code: "ArrowRight", ctrlKey: true, altKey: true });
  expect(useUi.getState().currentSessionId).toBe("s-a1");
  act(() => useUi.getState().openSettings("shortcuts"));
  for (const label of ["Quay lại tab", "Tiến tới tab"]) expect(await screen.findByText(label)).toBeInTheDocument();
});
