import { afterEach, expect, it, vi } from "vitest";
import { waitFor } from "@testing-library/react";

const { loaded, render } = vi.hoisted(() => ({ loaded: [] as string[], render: vi.fn() }));
vi.mock("react-dom/client", () => ({ createRoot: () => ({ render }) }));
vi.mock("./app/globalErrors", () => ({ installGlobalErrorHandlers: () => () => {} }));

afterEach(() => {
  vi.unstubAllEnvs();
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
] as const)("loads one module for dev=%s search=%s selector=%s", async (dev, search, selector, expected) => {
  vi.resetModules();
  vi.doMock("./app/App", () => { loaded.push("current"); return { default: () => null }; });
  vi.doMock("./next/App", () => { loaded.push("next"); return { default: () => null }; });
  vi.stubEnv("DEV", dev);
  vi.stubEnv("VITE_UI", selector);
  history.replaceState(null, "", "/" + search);
  await import("./main");
  await waitFor(() => expect(render).toHaveBeenCalledTimes(1));
  expect(loaded).toEqual([expected]);
});
