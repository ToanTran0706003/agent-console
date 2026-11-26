# Usage limit fixtures (M15-T01)

All four files are **SYNTHETIC**. No limit was reached and no model was called to make them: the M15 plan never spends
tokens on purpose. Each follows the types the installed CLI ships and the shapes already recorded in
`fixtures/protocol/claude-*.jsonl` (`rate_limit_event`) and `fixtures/protocol/codex-*.jsonl`
(`account/rateLimits/updated`). Ids are placeholders, times are epoch seconds of 20 to 24 November 2026, and the message
texts are the CLI's own wording with made-up times; the adapters never parse those texts.

| File | Case | Follows |
|---|---|---|
| `claude-limit-rejected.jsonl` | A turn refused at the 5-hour limit, account-wide: `rate_limit_event` with `status: "rejected"`, `rateLimitType: "five_hour"` and `resetsAt`, then the CLI's own error message (`error: "rate_limit"`) and a `result` with `is_error: true`. | claude 2.1.332: the zod schemas inside the CLI binary (`rate_limit_event`, `rate_limit_info`, the assistant `error` values, the `result` fields) |
| `claude-limit-model.jsonl` | The same at the weekly Opus limit (`rateLimitType: "seven_day_opus"`), a per-model bucket. | as above |
| `codex-limit-reached.jsonl` | A turn that fails at the account's 5-hour window: `account/rateLimits/updated` with `limitId: "codex"` and `rateLimitReachedType: "rate_limit_reached"`, then an `error` notification and `turn/completed` with `status: "failed"`, both with `codexErrorInfo: "usageLimitExceeded"`. | codex-cli 0.171.0: `codex app-server generate-ts` (`RateLimitSnapshot`, `RateLimitReachedType`, `TurnError`, `CodexErrorInfo`, `ErrorNotification`, `Turn`) |
| `codex-limit-model.jsonl` | The same for one model's own bucket: a `limitId` other than `codex`, with `normalModelSlug: "gpt-6.1-sol"`. The `limitId` value is made up. | as above |

Check that every line parses, from the repository root:

```
node -e 'for (const f of require("fs").readdirSync("fixtures/protocol/limits").filter(f => f.endsWith(".jsonl"))) { const lines = require("fs").readFileSync("fixtures/protocol/limits/" + f, "utf8").trim().split("\n"); lines.forEach(l => JSON.parse(l)); console.log(f, lines.length, "lines ok"); }'
```

What is proved and what is not: `docs/architecture/PROTOCOLS.md`, section "Usage limits (M15-T01)". When a real limit
happens (M15-T17 records one if it does), replace the matching file with the recorded lines under the same name.
