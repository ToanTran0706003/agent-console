import { expect, test } from "vitest";
import { en, vi } from "./index";

// S-VI-4: look12.reply is the allowed composer caret, not a settings path.
test.each([["vi", vi], ["en", en]] as const)("%s dictionary reserves chevron for the composer caret", (_, dictionary) => {
  expect(Object.entries(dictionary).filter(([key, value]) => key !== "look12.reply" && value.includes("›"))).toEqual([]);
  expect(dictionary["look12.reply"]).toContain("›");
});
