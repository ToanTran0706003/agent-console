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
  [true, "", "", "next"],
  [true, "?ui=old", "", "current"],
  [true, "?ui=old", "1", "next"],
  [false, "?ui=old", "", "next"],
  [false, "", "", "next"],
  [false, "?ui=old", "1", "next"],
  [false, "", "1", "next"],
] as const)("loads one module for dev=%s search=%s internal=%s", async (dev, search, internal, expected) => {
  vi.resetModules();
  vi.doMock("./app/App", () => { loaded.push("current"); return { default: () => null }; });
  vi.doMock("./next/App", () => { loaded.push("next"); return { default: () => null }; });
  vi.stubEnv("DEV", dev);
  vi.stubEnv("VITE_INTERNAL_BUILD", internal);
  history.replaceState(null, "", "/" + search);
  await import("./main");
  await waitFor(() => expect(render).toHaveBeenCalledTimes(1));
  expect(loaded).toEqual([expected]);
});
