import { beforeEach, expect, test } from "vitest";
import { setCurrentApi } from "../ipc/context";
import { FakeApi } from "../ipc/fake";
import { useNav } from "./nav";
import { useTabs } from "./tabs";
import { useUi } from "./ui";

beforeEach(() => {
  setCurrentApi(new FakeApi());
  useUi.getState().reset();
  useTabs.getState().reset();
  useNav.getState().reset();
});

// S-SH-5: every route is openSession, so every way to open a session is a visit
test("open_session_is_a_visit", () => {
  const ui = useUi.getState();
  ui.openSession("s-a1");
  ui.openSession("s-run");
  ui.openSession("s-run");
  ui.openSession("s-a1");
  expect(useNav.getState().history).toEqual(["s-a1", "s-run", "s-a1"]);
  expect(useNav.getState().cursor).toBe(2);
});
