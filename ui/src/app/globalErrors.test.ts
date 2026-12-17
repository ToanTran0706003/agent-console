import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { createElement } from "react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { setLanguage } from "../i18n";
import type { FakeApi } from "../ipc/fake";
import { hydrateDraft, useUnsent } from "../state/unsent";
import { renderWithApi } from "../test/render";
import { Flash, useFlash } from "../ui/flash";
import { installGlobalErrorHandlers, UI_ERROR_TOAST_EVERY_MS } from "./globalErrors";
import { reloadWindow } from "./reload";

let off: (() => void) | undefined;
let target: Window;
let api: FakeApi;
beforeEach(() => {
  setLanguage("en");
  api = renderWithApi(createElement(Flash)).api;
  target = new EventTarget() as Window;
  vi.spyOn(console, "error").mockImplementation(() => {});
});
afterEach(() => { off?.(); off = undefined; vi.useRealTimers(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

// S-RS-20
test("reload_saves_drafts_first", async () => {
  await hydrateDraft(api, "s-run");
  useUnsent.getState().set("s-run", { text: "last edit before reload", attachments: [] });
  expect(await api.draftGet("session", "s-run")).toBeNull();
  const reload = vi.fn(() => api.draftGet("session", "s-run"));
  const reloading = reloadWindow(reload);
  expect(reload).not.toHaveBeenCalled();
  await reloading;
  expect(reload).toHaveBeenCalledOnce();
  expect(await reload.mock.results[0]?.value).toMatchObject({ text: "last edit before reload" });
});
test("reload keeps the window and editing text when the save fails", async () => {
  await hydrateDraft(api, "s-run");
  useUnsent.getState().set("s-run", { text: "keep this draft" });
  api.failNext("draftPut", "disk full");
  const reload = vi.fn();
  await reloadWindow(reload);
  expect(reload).not.toHaveBeenCalled();
  expect(useUnsent.getState().bySession["s-run"]).toMatchObject({ text: "keep this draft" });
  expect(useUnsent.getState().saveErrors["s-run"]).toBe(true);
});

// S-RS-21, S-RS-20
test("uncaught_error_shows_one_toast_with_reload", async () => {
  const reload = vi.fn();
  vi.stubGlobal("location", { reload });
  off = installGlobalErrorHandlers(target);
  const error = new Error("private diagnostic");
  act(() => target.dispatchEvent(new ErrorEvent("error", { error, message: error.message })));
  expect(screen.getAllByRole("alert")).toHaveLength(1);
  expect(useFlash.getState().messages[0]).toMatchObject({ key: "ui-error", kind: "error" });
  expect(screen.getByText("Something went wrong in the window")).toBeInTheDocument();
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue();
  fireEvent.click(screen.getByRole("button", { name: "Copy details" }));
  expect(copy).toHaveBeenCalledWith(expect.stringContaining("private diagnostic"));
  expect(reload).not.toHaveBeenCalled();
  useUnsent.getState().set("s-run", { text: "toast reload draft" });
  fireEvent.click(screen.getByRole("button", { name: "Reload window" }));
  await waitFor(() => expect(reload).toHaveBeenCalledOnce());
  expect(await api.draftGet("session", "s-run")).toMatchObject({ text: "toast reload draft" });
  expect(console.error).toHaveBeenCalledWith(expect.any(String), error);
});

// S-RS-21
test("resize_observer_noise_is_ignored", () => {
  off = installGlobalErrorHandlers(target);
  for (const message of ["ResizeObserver loop limit exceeded", "ResizeObserver loop completed with undelivered notifications."]) {
    act(() => target.dispatchEvent(new ErrorEvent("error", { message })));
  }
  expect(useFlash.getState().messages).toHaveLength(0);
  expect(console.error).not.toHaveBeenCalled();
  act(() => target.dispatchEvent(new ErrorEvent("error", { message: "ResizeObserver setup genuinely failed" })));
  expect(screen.getByRole("alert")).toBeInTheDocument();
});

function reject(reason: unknown) {
  const event = new Event("unhandledrejection");
  Object.defineProperty(event, "reason", { value: reason });
  act(() => target.dispatchEvent(event));
}

// S-RS-21
test("rejections_toast_at_most_once_per_10s", () => {
  vi.useFakeTimers();
  expect(UI_ERROR_TOAST_EVERY_MS).toBe(10_000);
  off = installGlobalErrorHandlers(target);
  reject(new Error("first failure"));
  const firstId = useFlash.getState().messages[0]?.id;
  expect(firstId).toBeDefined();
  reject("second failure");
  expect(useFlash.getState().messages).toHaveLength(1);
  expect(useFlash.getState().messages[0]?.id).toBe(firstId);
  expect(useFlash.getState().messages[0]?.detail).toContain("first failure");
  act(() => vi.advanceTimersByTime(9_999));
  reject("too early");
  expect(useFlash.getState().messages).toHaveLength(0);
  act(() => vi.advanceTimersByTime(1));
  reject("third failure");
  expect(useFlash.getState().messages).toHaveLength(1);
  expect(useFlash.getState().messages[0]?.detail).toContain("third failure");
});

// S-RS-21
test("uninstall_removes_both_handlers", () => {
  const remove = vi.spyOn(target, "removeEventListener");
  off = installGlobalErrorHandlers(target);
  off();
  off = undefined;
  expect(remove.mock.calls.map(call => call[0])).toEqual(expect.arrayContaining(["error", "unhandledrejection"]));
  act(() => target.dispatchEvent(new ErrorEvent("error", { message: "after cleanup" })));
  reject("after cleanup");
  expect(useFlash.getState().messages).toHaveLength(0);
});
