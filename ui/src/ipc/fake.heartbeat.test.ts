import { expect, test, vi } from "vitest";
import { FakeApi } from "./fake";

// S-RS-22
test("fake_ui_pong_records_the_call", async () => {
  const api = new FakeApi();
  const ping = vi.fn();
  const off = api.on("ui-ping", ping);
  try {
    await api.uiPong(42);
    expect(api.calls).toEqual([{ name: "uiPong", args: [42] }]);
    expect(ping).not.toHaveBeenCalled();
  } finally { off(); }
});
