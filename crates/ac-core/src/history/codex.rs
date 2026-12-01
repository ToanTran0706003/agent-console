//! Codex session files: `<codex home>\sessions\YYYY\MM\DD\rollout-*.jsonl`.
//!
//! No parser yet. The format is recorded by M25-T01's Codex half, which is BLOCKED because the Codex CLI is not
//! installed on the team machine; until it lands, the scan registers Codex roots and reads none of their files (so no
//! Codex conversation is listed as "cannot read"). The parser is written against `fixtures/history/codex-rollout.jsonl`
//! when that file exists, with `codex_fixture_parses_to_one_row`.
