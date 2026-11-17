import { test } from "node:test";
import assert from "node:assert/strict";
import { readVersions, mismatchMessage } from "./check-version.mjs";

test("reads the three versions", () => {
  const v = readVersions(process.cwd());
  assert.deepEqual(Object.keys(v).sort(), ["cargo", "pkg", "tauri"]);
});

test("mismatch message lists all three", () => {
  assert.equal(mismatchMessage({ pkg: "0.1.0", cargo: "0.1.1", tauri: "0.1.0" }),
    "Version mismatch: package.json 0.1.0, src-tauri/Cargo.toml 0.1.1, tauri.conf.json 0.1.0");
  assert.equal(mismatchMessage({ pkg: "0.1.0", cargo: "0.1.0", tauri: "0.1.0" }), null);
});
