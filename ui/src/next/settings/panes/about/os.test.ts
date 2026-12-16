import { expect, it, vi } from "vitest";
import { describeOs } from "./os";

const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0";
const reports = (values: Record<string, string>) => ({ platform: "Windows", getHighEntropyValues: vi.fn(async () => values) });

// S-SE-1, M20-T18: the page cannot call the OS; it reads what the WebView reports about it, and says so.
it("names Windows 11 or 10 from the platform version the WebView reports, with its architecture", async () => {
  expect(await describeOs({ userAgent: WINDOWS, userAgentData: reports({ platformVersion: "19.0.0", architecture: "x86", bitness: "64" }) })).toBe("Windows 11 (x64)");
  expect(await describeOs({ userAgent: WINDOWS, userAgentData: reports({ platformVersion: "13.0.0", architecture: "arm", bitness: "64" }) })).toBe("Windows 11 (arm64)");
  expect(await describeOs({ userAgent: WINDOWS, userAgentData: reports({ platformVersion: "10.0.0", architecture: "x86", bitness: "32" }) })).toBe("Windows 10 (x86)");
});

it("says Windows NT 10.0 when only the user agent is known, because it cannot tell 10 from 11", async () => {
  expect(await describeOs({ userAgent: WINDOWS })).toBe("Windows NT 10.0 (x64)");
  const blocked = { platform: "Windows", getHighEntropyValues: vi.fn(async () => { throw new Error("blocked"); }) };
  expect(await describeOs({ userAgent: WINDOWS, userAgentData: blocked })).toBe("Windows NT 10.0 (x64)");
  expect(blocked.getHighEntropyValues).toHaveBeenCalledOnce();
});

it("reads other systems from the user agent, and gives null for an unknown one", async () => {
  expect(await describeOs({ userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)" })).toBe("macOS");
  expect(await describeOs({ userAgent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko)" })).toBe("Linux (x64)");
  expect(await describeOs({ userAgent: "jsdom" })).toBeNull();
  expect(await describeOs({ userAgent: "" })).toBeNull();
});
