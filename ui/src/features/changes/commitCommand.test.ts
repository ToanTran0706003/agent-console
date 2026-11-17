import { expect, test } from "vitest";
import { commitCommandText } from "./commitCommand";

// The same cases as the Rust `commit_command_text_escapes_for_powershell` (crates/ac-core/tests/git_changes.rs).
test("commit_command_text_escapes_for_powershell", () => {
  expect(commitCommandText("fix: it's $HOME `x`")).toBe("git commit -m 'fix: it''s $HOME `x`'");
  expect(commitCommandText("a\n\nb")).toBe("git commit -m 'a\n\nb'");
});

test("a message with only quotes, and an empty one, stay valid literals", () => {
  expect(commitCommandText("''")).toBe("git commit -m ''''''");
  expect(commitCommandText("")).toBe("git commit -m ''");
});
