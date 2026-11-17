import { expect, test } from "vitest";
import { defaultBase, resolveSmart } from "./smart";

test("smart_existing_branch_checks_out", () => expect(resolveSmart("feat/x", ["main", "feat/x"], null)).toEqual({ branch: "feat/x" }));
// S-LG-2
test("smart ticket", () => expect(resolveSmart("fix STT-69 total", ["main"], "STT-\\d+")).toEqual({ name: "STT-69" }));
test("smart free text", () => expect(resolveSmart("Sửa tổng", ["main"], null)).toEqual({ name: "Sửa tổng" }));
test("smart empty", () => expect(resolveSmart("  ", ["main"], null)).toEqual({}));
test("defaultBase prefers develop", () => {
  expect(defaultBase(["main", "develop"], "main")).toBe("develop");
  expect(defaultBase(["main"], "main")).toBe("main");
});

// Extras beyond the plan.
test("a branch beats a ticket pattern, and the text is trimmed before it is compared", () => {
  expect(resolveSmart("  STT-69  ", ["main", "STT-69"], "STT-\\d+")).toEqual({ branch: "STT-69" });
  expect(resolveSmart("  Sửa tổng  ", ["main"], null)).toEqual({ name: "Sửa tổng" });
});
test("a ticket pattern is case-sensitive, as the ledger reads it, and one that does not compile matches nothing", () => {
  expect(resolveSmart("fix stt-69", ["main"], "STT-\\d+")).toEqual({ name: "fix stt-69" });
  expect(resolveSmart("fix STT-69", ["main"], "STT-(\\d+")).toEqual({ name: "fix STT-69" });
});
test("defaultBase keeps the repo's default branch when there is no develop", () => expect(defaultBase(["trunk", "x"], "trunk")).toBe("trunk"));
