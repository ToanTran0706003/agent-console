import { afterEach, expect, it, vi } from "vitest";
import { waitFor } from "@testing-library/react";

const { loaded, render } = vi.hoisted(() => ({ loaded: [] as string[], render: vi.fn() }));
vi.mock("react-dom/client", () => ({ createRoot: () => ({ render }) }));
vi.mock("./app/globalErrors", () => ({ installGlobalErrorHandlers: () => () => {} }));

afterEach(() => {
  vi.unstubAllEnvs();
  vi.restoreAllMocks();
  localStorage.removeItem("termplex.internal.ui");
  history.replaceState(null, "", "/");
  loaded.length = 0;
  render.mockClear();
});

it.each([
  [true, "", "", "current"],
  [true, "?ui=other", "unknown", "current"],
  [true, "?ui=next&lang=en", "", "next"],
  [true, "", "next", "next"],
  [true, "?ui=next", "next", "next"],
  [false, "?ui=next", "next", "current"],
  [false, "", "next", "current"],
  [false, "?ui=next", "", "current"],
  [false, "", "next", "next", "1", ""],
  [false, "", "next", "current", "1", "current"],
  [false, "", "", "next", "1", "next"],
  [false, "", "next", "current", "", "next"],
] as const)("loads one module for dev=%s search=%s selector=%s (case %#)", async (dev, search, selector, expected, internal = "", preference = "") => {
  vi.stubEnv("VITE_INTERNAL_BUILD", internal);
  if (preference) localStorage.setItem("termplex.internal.ui", preference);
  const read = vi.spyOn(Storage.prototype, "getItem");
  vi.resetModules();
  vi.doMock("./app/App", () => { loaded.push("current"); return { default: () => null }; });
  vi.doMock("./next/App", () => { loaded.push("next"); return { default: () => null }; });
  vi.stubEnv("DEV", dev);
  vi.stubEnv("VITE_UI", selector);
  history.replaceState(null, "", "/" + search);
  await import("./main");
  await waitFor(() => expect(render).toHaveBeenCalledTimes(1));
  if (!internal) expect(read).not.toHaveBeenCalledWith("termplex.internal.ui");
  expect(loaded).toEqual([expected]);
});
