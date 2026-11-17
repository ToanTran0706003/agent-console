import { expect, test } from "vitest";
import { FakeApi } from "./fake";

test("uiSetOpenSession and notifyTest are commands: logged with their arguments, and they can fail", async () => {
  const api = new FakeApi();
  await api.uiSetOpenSession("s-run");
  await api.uiSetOpenSession(null);
  await api.notifyTest();
  expect(api.calls).toEqual([
    { name: "uiSetOpenSession", args: ["s-run"] },
    { name: "uiSetOpenSession", args: [null] },
    { name: "notifyTest", args: [] },
  ]);
  api.failNext("notifyTest", "Windows refused the toast");
  await expect(api.notifyTest()).rejects.toThrow("Windows refused the toast");
  await expect(api.notifyTest()).resolves.toBeUndefined();
});

test("open-session reaches a subscriber with the session id", () => {
  const api = new FakeApi();
  const got: string[] = [];
  const off = api.on("open-session", ({ id }) => got.push(id));
  api.emit("open-session", { id: "s-wait" });
  off();
  api.emit("open-session", { id: "s-run" });
  expect(got).toEqual(["s-wait"]);
});
