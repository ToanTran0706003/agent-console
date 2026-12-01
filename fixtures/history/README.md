# Session files (M25-T01)

Recorded session files of the agent CLIs, for the history scanner (M25-T02). PROTOCOLS.md "Session files on disk" says
which fields the parser reads; these files are what it is tested against.

| File | CLI | Recorded |
|---|---|---|
| `claude-session.jsonl` | Claude Code 2.1.333 | 02/12/2026 |
| `codex-rollout.jsonl` | Codex | not yet: the Codex CLI is not installed on the team machine (M25-T01 BLOCKED line) |

## How they were made

`live_claude_session_file_and_resume_folder` (`crates/ac-core/tests/live_agents.rs`, `AC_LIVE=1`) ran one short
conversation of two turns in a throwaway git repo, with the CLI's default login, through the CLI only, as the app runs it.
With `AC_LIVE_HISTORY_COPY` set, it copied the conversation's own file (found by exact path, never by listing) right after
the two turns, before the resume checks added theirs. Nothing else under the CLI's folder was opened. The copy folder must
be outside the repository, and the test refuses one inside it: the raw copy holds the account ids, the system prompt and
the user's instruction files.

## How they were scrubbed

A script outside the repo rewrote the lines. It kept every line, its kind and its keys, the conversation's own ids
(`sessionId`, `uuid`, `parentUuid`, `promptId`, `requestRef`: the machine made them and they are random), the
timestamps, the versions and the models, and changed this:

- the conversation's folder (its `cwd`, with `\` or `/`, any case) became `C:\work\demo`;
- the user's home folder became `C:\Users\demo`, and the user name alone `demo`;
- the two prompts became `first prompt` and `second prompt`, and the made-up code word they carried `kestrel0000`;
- the content of every `attachment` line (instruction files, skill and agent lists, the system prompt, hook output) and
  of the `api-request`, `api-request-blob` and `api-request-shape` lines became a short placeholder;
- the account and organisation ids became `00000000-0000-0000-0000-000000000000`, and the id of the session that
  launched this one (`derived-from`) `00000000-0000-0000-0000-000000000001`;
- the hooks' command lines became `hook (scrubbed)`;
- `entrypoint`, which named the program the test ran under, became `sdk-cli`;
- the ids the API issued (`msg_…`, `req_…`, `event_…`) and the hashes of the request before the scrub (`shapeHash`,
  `hash`) became fakes of the same prefix and length, digits only, one fake per original value, so the references
  between lines still match.

Then it checked the output for the home folder, the user name, the temp folder, anything shaped like an email, the
original account, session and API ids and any hook command. Every one of the 52 lines was read before the commit, and
again in the review. The model's answers ("noted", "ok") and the CLI's own title are left as they were, apart from the
code word. The file went from 429 KB to 20 KB.
