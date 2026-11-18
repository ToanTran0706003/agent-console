import { expect, it } from "vitest";
import { en, vi } from "../../i18n";

// S-BG-1
// S-BG-3
// The caps live in Rust (crates/ac-core/src/background.rs) and `bg_limits_are_the_documented_literals` in
// crates/ac-core/src/background/tests.rs pins them. The hint under the Image row repeats the numbers: when a cap changes,
// that test and this one both fail until the code, the strings and the docs agree.
it.each([["en", en], ["vi", vi]] as const)("the %s limits hint states the documented caps", (_language, dictionary) => {
  const text = dictionary["settings.bg.limits"]!;
  for (const literal of ["20 MB", "3840 x 2160", "40 MB", "1920 x 1080"]) expect(text, literal).toContain(literal);
});
