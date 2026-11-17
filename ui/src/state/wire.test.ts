import { expect, test } from "vitest";
import { FakeApi } from "../ipc/fake";
import { mkSession } from "../test/factories";
import { useProjects } from "./projects";
import { useSessions } from "./sessions";
import { useTranscript } from "./transcript";
import { wireStores } from "./wire";

test("wireStores sends projects-changed to the projects store and session events to the sessions store, until it is undone", () => {
  const api = new FakeApi();
  useProjects.getState().reset();
  useSessions.getState().reset();
  const off = wireStores(api);
  api.emit("projects-changed", api.seed.projects);
  expect(useProjects.getState().projects.map(p => p.id)).toEqual(["a", "b", "c"]);
  api.emit("session-changed", mkSession({ id: "x", project_id: "a" }));
  expect(useSessions.getState().byId.x).toBeDefined();
  api.emit("session-removed", { id: "x" });
  expect(useSessions.getState().byId.x).toBeUndefined();
  off();
  api.emit("session-changed", mkSession({ id: "y", project_id: "a" }));
  api.emit("projects-changed", []);
  expect(useSessions.getState().byId.y).toBeUndefined();
  expect(useProjects.getState().projects).toHaveLength(3);
});

test("a project that disappears takes its sessions out of the store (the core drops them without session-removed)", async () => {
  const api = new FakeApi();
  useProjects.getState().reset();
  useSessions.getState().reset();
  await useSessions.getState().load(api);
  const off = wireStores(api);
  expect(Object.values(useSessions.getState().byId).some(s => s.project_id === "b")).toBe(true);
  await api.projectRemove("b");
  expect(Object.values(useSessions.getState().byId).some(s => s.project_id === "b")).toBe(false);
  expect(Object.values(useSessions.getState().byId).some(s => s.project_id === "a")).toBe(true);
  off();
});

test("assistant-delta reaches the transcript store as a draft, until it is undone", () => {
  const api = new FakeApi();
  useTranscript.getState().reset();
  const off = wireStores(api);
  api.emit("assistant-delta", { session_id: "s-run", id: "msg_1", delta: "Hel" });
  api.emit("assistant-delta", { session_id: "s-run", id: "msg_1", delta: "lo" });
  expect(useTranscript.getState().drafts["s-run"]).toEqual({ id: "msg_1", text: "Hello" });
  off();
  api.emit("assistant-delta", { session_id: "s-run", id: "msg_1", delta: "!" });
  expect(useTranscript.getState().drafts["s-run"]?.text).toBe("Hello");
});
