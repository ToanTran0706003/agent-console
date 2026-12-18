import { expect, test } from "vitest";
import { FakeApi } from "./fake";

test("m34_stop_all_local_is_explicit_and_counted", async () => {
  const api = new FakeApi();
  await api.ptyOpen("one", 80, 24, () => {});
  await api.ptyOpen("two", 80, 24, () => {});
  expect(await api.hostStopAllLocal([])).toBe(0);
  const keys = (await api.ptyList()).map(info => info.id);
  await api.ptyOpen("new", 80, 24, () => {});
  expect(await api.hostStopAllLocal(keys)).toBe(2);
  expect(await api.hostStopAllLocal(keys)).toBe(0);
  expect((await api.ptyList()).map(info => info.id)).toEqual(["new"]);
});

test("m34_local_stop_refuses_remote_transport_without_stopping_local", async () => {
  const api = new FakeApi();
  await api.ptyOpen("local", 80, 24, () => {});
  await api.ptyOpen("host-quick:remote", 80, 24, () => {});
  await expect(api.hostStopAllLocal(["local", "host-quick:remote"])).rejects.toThrow("Remote terminal operation refused");
  expect(await api.ptyList()).toHaveLength(2);
});
