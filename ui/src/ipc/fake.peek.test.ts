import { expect, test } from "vitest";
import { FakeApi } from "./fake";

// S-VI-11: peeking neither consumes unread messages nor attaches a terminal.
test("peek exposes a receipt and shell tail without mutating a session", async () => {
  const api = new FakeApi();
  const session = api.seed.sessions.find(s => s.id === "s-start")!;
  const receipt = { seq: 1, at: "2026-12-01T00:00:00Z", event: { type: "turn_completed" as const, duration_ms: 1200, input_tokens: 5, output_tokens: 2, cost_usd: 0.01 } };
  api.seed.transcripts[session.id] = [receipt];
  api.seed.terminalTails = { [session.id]: ["old", "one", "two", "three"] };
  expect((await api.sessionPeek(session.id)).last_turn_completed).toEqual(receipt);
  expect((await api.sessionPeek(session.id)).terminal_tail).toEqual([]);
  session.mode = "terminal";
  session.agent = "blank";
  const before = structuredClone(session);
  expect((await api.sessionPeek(session.id)).terminal_tail).toEqual(["one", "two", "three"]);
  expect(session).toEqual(before);
  api.seed.transcripts[session.id]!.push({ seq: 2, at: receipt.at, event: { type: "user_message", text: "again", attachments: [], steered: false } });
  expect((await api.sessionPeek(session.id)).last_turn_completed).toBeNull();
  expect(api.calls.every(call => call.name === "sessionPeek")).toBe(true);
});

// S-TEAM-4
test.each([
  [String.raw`"C:\x\pwsh.exe" -Command 'git push'`, true],
  [String.raw`"C:\x\pwsh.exe" -Command 'git -C x push origin'`, true],
  ['bash -lc "git push"', true],
  [String.raw`"C:\Program Files\Git\cmd\git.exe" push`, true],
  [String.raw`"C:\x\pwsh.exe" -Command 'Remove-Item -Recurse x'`, true],
  [String.raw`"C:\x\pwsh.exe" -Command 'git status'`, false],
  [String.raw`"C:\x\pwsh.exe" -Command 'Set-Content -Path mode.txt -Value ok'`, false],
  [`bash -lc "/usr/bin/git -C x 'push' origin"`, true],
  ["`git.exe` `push`", true],
  [String.raw`"C:\work\AppData\Local\Programs\PowerShell\7\pwsh.exe" -Command 'git -C x push origin'`, true],
  ["git -C x push", true], ["git --git-dir=y push", true], ["git -c a=b push", true],
  ["git\tpush", true], ["git    push", true], ["ri -Recurse x", true],
  ["git status; git push", true], ["echo push", false], ["git log --grep push", false],
  ["GIT.EXE --work-tree x --git-dir y push", true], ["git -C push status", false],
  ["git status && git -C x push", true], ["git status || git -C x push", true],
  ["echo x | git -C x push", true], ["git status\ngit -C x push", true],
] as const)("shell permission risk: %s", async (command, risky) => {
  const api = new FakeApi();
  api.seed.transcripts["s-start"] = [{ seq: 1, at: "t", event: {
    type: "permission_requested", request_id: "r", tool: "Bash", input: { command }, reason: null, deadline: "t",
  } }];
  expect((await api.sessionPeek("s-start")).pending_permission!.risky).toBe(risky);
});

// S-TEAM-4
test.each([
  [[{ path: "C:\\W\\a", kind: { type: "add" }, diff: "hi\n" }], false],
  [[{ path: "C:\\W\\a", kind: { type: "update" } }, { path: "C:\\outside\\b", kind: { type: "add" } }], true],
  [[{ path: "C:\\W\\a", kind: { type: "delete" } }], true],
] as const)("Codex file approval risk: %j", async (changes, risky) => {
  for (const tool of ["Write", "Edit", "MultiEdit", "NotebookEdit"]) {
    const api = new FakeApi();
    api.seed.sessions.find(s => s.id === "s-start")!.cwd = "C:\\W";
    api.seed.transcripts["s-start"] = [{ seq: 1, at: "t", event: {
      type: "permission_requested", request_id: "r", tool, input: { changes }, reason: null, deadline: "t",
    } }];
    expect((await api.sessionPeek("s-start")).pending_permission!.risky, tool).toBe(risky);
  }
});

// S-TEAM-4
test("permission risk uses lexical Windows components and command arrays", async () => {
  const api = new FakeApi();
  const session = api.seed.sessions.find(s => s.id === "s-start")!;
  for (const [cwd, tool, input, risky] of [
    ["C:\\W", "Write", { file_path: "c:\\w\\inside.txt" }, false],
    ["C:\\W", "Edit", { file_path: "src\\inside.txt" }, false],
    ["C:\\W", "MultiEdit", { file_path: "src\\..\\inside.txt" }, true],
    ["C:\\W", "NotebookEdit", { notebook_path: "C:\\outside\\a.ipynb" }, true],
    ["C:\\W", "Bash", { command: ["GIT", "PUSH"] }, true],
    ["\\\\server\\share\\wt", "Write", { file_path: "\\server\\share\\wt\\a" }, true],
  ] as const) {
    session.cwd = cwd;
    api.seed.transcripts[session.id] = [{ seq: 1, at: "t", event: {
      type: "permission_requested", request_id: "r", tool, input, reason: null, deadline: "2026-11-17T10:00:00Z",
    } }];
    expect((await api.sessionPeek(session.id)).pending_permission!.risky, `${cwd} ${tool} ${JSON.stringify(input)}`).toBe(risky);
  }
});

test("sessionPeek of the session that waits for a permission: the request, its command, and the last words", async () => {
  const api = new FakeApi();
  const peek = await api.sessionPeek("s-perm");
  expect(peek).toEqual({
    session_id: "s-perm",
    pending_permission: { request_id: "req-1", tool: "Bash", input_summary: "git push", deadline: expect.any(String), risky: true },
    last_agent_text: "Mình sẽ chạy git push.",
    last_error: null,
    last_notice: null,
    last_turn_completed: null,
    terminal_tail: [],
  });
  expect(Date.parse(peek.pending_permission!.deadline)).toBeGreaterThan(Date.now());
  expect(api.calls.at(-1)).toEqual({ name: "sessionPeek", args: ["s-perm"] });
});

test("sessionPeek follows the transcript: an answered request is no longer pending, an error ends when the user writes", async () => {
  const api = new FakeApi();
  await api.sessionPermission("s-perm", "req-1", { type: "allow" });
  expect((await api.sessionPeek("s-perm")).pending_permission).toBeNull();
  // s-a2 failed: its error shows until a message of the user follows it
  expect((await api.sessionPeek("s-a2")).last_error).toBe("API Error: Connection error.");
  await api.sessionSend("s-a2", "try again", [], false);
  expect((await api.sessionPeek("s-a2")).last_error).toBeNull();
});

test("a session with no transcript, or none that says anything, peeks at nothing; an unknown one rejects", async () => {
  const api = new FakeApi();
  expect(await api.sessionPeek("s-start")).toEqual({ session_id: "s-start", pending_permission: null, last_agent_text: null, last_error: null, last_notice: null, last_turn_completed: null, terminal_tail: [] });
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
