import { act, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { useUi } from "../state/ui";
import { renderWithApi } from "../test/render";
import App from "./App";

const SID = "s-perm";

const reported = (api: FakeApi) => api.calls.filter(c => c.name === "uiSetOpenSession").map(c => c.args[0]);

// S-NT-1
test("open_session_event_opens_it", async () => {
  const { api } = renderWithApi(<App />);
  act(() => api.emit("open-session", { id: SID }));
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: SID });
});

// S-NT-1
test("open-session works from another view, and again after the window was left alone", async () => {
  const { api } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  act(() => useUi.getState().setView("grid"));
  act(() => api.emit("open-session", { id: "s-run" }));
  expect(useUi.getState()).toMatchObject({ view: "chat", currentSessionId: "s-run" });
  act(() => api.emit("open-session", { id: SID }));
  expect(useUi.getState().currentSessionId).toBe(SID);
});

test("reports_open_session_to_backend", async () => {
  const { api } = renderWithApi(<App />);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(reported(api)).toEqual([null])); // the chat view with nothing open
  await act(async () => useUi.getState().openSession(SID));
  await waitFor(() => expect(reported(api).at(-1)).toBe(SID));
  act(() => useUi.getState().setView("grid"));
  await waitFor(() => expect(reported(api).at(-1)).toBe(null));
  act(() => useUi.getState().setView("chat"));
  await waitFor(() => expect(reported(api).at(-1)).toBe(SID));
  act(() => useUi.getState().openSettings("accounts"));
  await waitFor(() => expect(reported(api).at(-1)).toBe(null));
});

test("it tells the backend only when what is open changes, and not before the app is ready", async () => {
  const { api } = renderWithApi(<App />);
  expect(reported(api)).toEqual([]); // still loading: nothing to report
  await screen.findByText("Xem song song");
  await waitFor(() => expect(reported(api)).toEqual([null]));
  act(() => useUi.getState().setDetailsTab("changes")); // not what the backend cares about
  act(() => useUi.getState().setSidebarCollapsed(true));
  expect(reported(api)).toEqual([null]);
});

test("a failing report is only logged: the app goes on", async () => {
  const api = new FakeApi();
  api.failNext("uiSetOpenSession", "core not ready");
  renderWithApi(<App />, api);
  await screen.findByText("Xem song song");
  await waitFor(() => expect(reported(api)).toEqual([null]));
  await act(async () => useUi.getState().openSession(SID));
  await waitFor(() => expect(reported(api).at(-1)).toBe(SID));
});
