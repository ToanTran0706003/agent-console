import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// S-VI-7, S-VM-13
test("fake_api_records_open_at_without_launching_an_editor", async () => {
  const api = new FakeApi();
  await api.openInEditorAt("ssh:box", "/home/u/a.ts", 42, 7);
  expect(api.calls.at(-1)).toEqual({ name: "openInEditorAt", args: ["ssh:box", "/home/u/a.ts", 42, 7] });
  api.failNext("openInEditorAt", "[path_missing] refused");
  await expect(api.openInEditorAt("local", "C:\\a.ts", 3)).rejects.toThrow("[path_missing] refused");
  await expect(api.openInEditorAt("local", "C:\\a.ts", 3)).resolves.toBeUndefined();
  expect(api.calls.at(-1)).toEqual({ name: "openInEditorAt", args: ["local", "C:\\a.ts", 3, undefined] });
});
