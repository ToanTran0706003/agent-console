import { expect, test } from "vitest";
import { en, vi } from "./index";

// S-VI-4
test.each([["vi", vi], ["en", en]] as const)("no_dictionary_value_has_a_chevron %s", (_, dictionary) => {
  expect(Object.entries(dictionary).filter(([, value]) => value.includes("›"))).toEqual([]);
});
