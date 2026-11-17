import { expect, test } from "vitest";
import { FakeApi } from "./fake";

test("sessionPeek of the session that waits for a permission: the request, its command, and the last words", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  expect(peek).toEqual({
    session_id: "s-perm",
    pending_permission: { request_id: "req-1", tool: "Bash", input_summary: "git push", deadline: expect.any(String) },
    last_agent_text: "Mình sẽ chạy git push.",
    last_error: null,
  });
  expect(Date.parse(peek.pending_permission!.deadline)).toBeGreaterThan(Date.now());
  expect(api.calls.at(-1)).toEqual({ name: "sessionPeek", args: ["s-perm"] });
});

test("sessionPeek follows the transcript: an answered request is no longer pending, an error ends when the user writes", async () => {
  const api = new FakeApi();
  await api.sessionPermission("s-perm", "req-1", { type: "allow" });
  expect((await api.sessionPeek("s-perm")).pending_permission).toBeNull();
  // s-a2 failed: its error shows until a message of the user follows it
  expect((await api.sessionPeek("s-a2")).last_error).toBe("The agent stopped: its connection was lost");
  await api.sessionSend("s-a2", "try again", [], false);
  expect((await api.sessionPeek("s-a2")).last_error).toBeNull();
});

test("a session with no transcript, or none that says anything, peeks at nothing; an unknown one rejects", async () => {
  const api = new FakeApi();
  expect(await api.sessionPeek("s-start")).toEqual({ session_id: "s-start", pending_permission: null, last_agent_text: null, last_error: null });
  await expect(api.sessionPeek("nope")).rejects.toThrow("not found: session nope");
  api.failNext("sessionPeek", "database is locked");
  await expect(api.sessionPeek("s-run")).rejects.toThrow("database is locked");
});

test("the one-line summary of a request is its command, else its file, else its input as JSON, cut to 200 characters", async () => {
  const api = new FakeApi();
  const ask = (input: unknown) => {
    api.seed.transcripts["s-start"] = [{ seq: 1, at: "t", event: { type: "permission_requested", request_id: "r", tool: "T", input, reason: null, deadline: "2026-11-17T10:00:00Z" } }];
    return api.sessionPeek("s-start").then(p => p.pending_permission!.input_summary);
  };
  expect(await ask({ command: "git push", file_path: "x" })).toBe("git push");
  expect(await ask({ file_path: "C:\\w\\a.txt", content: "hi" })).toBe("C:\\w\\a.txt");
  expect(await ask({ pattern: "TODO", path: "." })).toBe('{"pattern":"TODO","path":"."}');
  expect(Array.from(await ask({ command: "đ".repeat(300) }))).toHaveLength(200);
});

test("only the newest 200 items are looked at", async () => {
  const api = new FakeApi();
  api.seed.transcripts["s-start"] = [
    { seq: 1, at: "t", event: { type: "permission_requested", request_id: "old", tool: "Bash", input: { command: "ls" }, reason: null, deadline: "2026-11-17T10:00:00Z" } },
    ...Array.from({ length: 200 }, (_, i) => ({ seq: i + 2, at: "t", event: { type: "notice" as const, text: `n${i}` } })),
  ];
  expect((await api.sessionPeek("s-start")).pending_permission).toBeNull();
});
