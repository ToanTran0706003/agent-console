import { expect, it } from "vitest";
import type { DbError } from "../bindings/DbError";
import { errorText } from "./errorText";

// S-DB-1
it("keeps raw messages from DbError, other message objects, Error and strings", () => {
  const error: DbError = { kind: "auth", message: "server text", sqlstate: "28P01", detail: null, hint: null, position: null, rejection: null };
  expect(errorText(error)).toBe("server text");
  expect(errorText({ message: "driver text" })).toBe("driver text");
  expect(errorText(new Error("fake text"))).toBe("fake text");
  expect(errorText("raw text")).toBe("raw text");
  expect(errorText(null)).toBe("null");
});
