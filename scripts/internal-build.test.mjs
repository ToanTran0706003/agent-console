import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

test("internal build has a separate identity and no system integrations", () => {
  const read = name => JSON.parse(readFileSync(new URL("../src-tauri/" + name, import.meta.url), "utf8"));
  const base = read("tauri.conf.json");
  const overlay = read("tauri.internal.conf.json");
  assert.notEqual(overlay.identifier, base.identifier);
  assert.equal(overlay.identifier, "com.agentconsole.app.internal");
  assert.equal(overlay.productName, "Termplex Internal");
  assert.equal(overlay.app.windows[0].title, overlay.productName);
  assert.equal(overlay.bundle.windows.nsis.installMode, "currentUser");
  for (const config of [base, overlay]) {
    assert.doesNotMatch(JSON.stringify(config), /updater|deep[-_]?link|fileAssociations?|autostart|protocolHandler/i);
  }
});
