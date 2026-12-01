import { expect, test } from "vitest";
import { mkSession } from "../../test/factories";
import { needsYou, statusVisual } from "./status";
// S-GL-7
 test("reconnecting_by_itself_is_grey", () => {
  const session = mkSession({ state: "disconnected", reconnect: { attempt: 2, next_in_s: 15 } });
  expect(statusVisual(session)).toBe("idle");
  expect(needsYou(session)).toBe(false);
  expect(statusVisual({ ...session, reconnect: null })).toBe("attention");
  expect(needsYou({ ...session, reconnect: null })).toBe(true);
});
