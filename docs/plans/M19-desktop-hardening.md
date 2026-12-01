# M19 — Desktop vững & ảnh trong chat (Desktop hardening and images in chat) Implementation Plan

Five promises that answer why users left a competitor (data lost by an update, silent telemetry, flashing console
windows, a database that grows without end) and the chat images users expect: thumbnails in the message box and in the
transcript, the images an agent reads, and a viewer.

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:subagent-driven-development or superpowers:executing-plans.
> Steps use checkbox (`- [ ]`) syntax.

**Goal:** S-HD-1..5 and S-IMG-1..4 (SPEC §25). Approved by the user 25/11/2026 ("oke duyệt"); runs right after M13,
before M14 (ROADMAP letter K). Tasks are ordered by value ÷ effort.

**Done criteria:**
- No test touches the user's real data folder, real database or network: every test uses a `TempDir` and the existing
  fakes; the guard tests of T02/T03 read source files only.
- No data loss: a failed backup migrates nothing (`backup_failure_blocks_migration`, T01); compaction deletes no row
  (`compact_keeps_every_row`, T05).
- No new crate, npm package, Windows feature, Tauri plugin or capability. ARCHITECTURE §1 is unchanged.
- `npm run check` is green and `node scripts/traceability.mjs --check` passes with S-HD-1..5 and S-IMG-1..4 covered.
- UI tasks get screenshots light/dark × vi/en.

**Architecture:** ARCHITECTURE §21 (added by T00).
- **Core:** `db/backup.rs` (new, T01), `storage.rs` (new, T05), `chat_image.rs` (new, T06); caps in
  `agents/claude.rs` and `agents/codex.rs` (T04); `open.rs` gains `reveal_file` and `open_file` (T09).
- **Guards:** `crates/ac-core/tests/source_guards.rs` (new, T02 + T03) scans `crates/ac-core/src` and `src-tauri/src`.
- **IPC:** new `storage_info`, `storage_compact`, `chat_image`, `reveal_file`, `open_file`. No new event.
- **UI:** `ui/src/features/chat/images/` (new): `useChatImage.ts` (cache), `ImageTile.tsx`, `ImageViewerDialog.tsx`.

**Tech stack:** Rust (rusqlite `VACUUM INTO`, existing `proc::cmd`, `files::image_mime`), Tauri 2 commands, React 19 +
TS, Vitest. The viewer reuses `ui/src/features/files/ImageView.tsx`.

**Spec:** SPEC §25 (added by T00); amended: S-CH-2, S-CH-4. Reused: S-DT-9 (viewer zoom), S-BG-2 (no path built from a
request without an allow-list), S-SE-2 (settings rows).

---

### Task M19-T00 (D): Spec, architecture, traceability

**Files:** `docs/product/SPEC.md` (§25), `docs/architecture/ARCHITECTURE.md` (§21), `docs/product/TRACEABILITY.md`
(accepted gaps "planned in M19-Tnn" for S-HD-1..5, S-IMG-1..4), `docs/plans/ROADMAP.md`.

- [ ] SPEC §25 and ARCHITECTURE §21 as in this plan; `node scripts/traceability.mjs --check` green.

---

### Task M19-T01 (R): Back up the database before a schema change

**Files:** `crates/ac-core/src/db/backup.rs` (new), `crates/ac-core/src/db/mod.rs` (`migrate` calls it),
`src-tauri/src/state.rs` (startup error text names the backup or the folder), `ui/src/i18n/{vi,en}.ts` only if the
startup error screen needs new keys.

**Depends:** T00. **Flags:** migration, data loss → CEO security/data review.

**Interfaces:**
```rust
/// Called by `migrate` before `to_latest`, only for a file database whose user_version is > 0 and < latest.
pub(crate) fn backup_before_migration(conn: &Connection, db_path: &Path, from: usize) -> Result<Option<PathBuf>>;
// writes <db_dir>/db-backups/agent-console-v<from>-<yyyymmdd-HHMMss>.db with `VACUUM INTO ?1` (path bound, never
// formatted into SQL); creates the folder; refuses to overwrite (adds -2, -3 … on a clash).
pub(crate) fn prune_backups(dir: &Path, keep: usize) -> Result<()>;   // keep = 3, newest by file name; after success only
```
- `Db::open(path)` passes the path down (`Db::init` gains `Option<&Path>`; in-memory passes `None`).
- Migration failure: `CoreError::Invalid("database migration failed: … The data as it was is in <backup path>")`.
- Backup failure: `CoreError::Invalid("could not back up the database before updating it: <io error>. Free some
  space in <folder> and start again.")`, and `to_latest` is not called.

- [x] **Failing tests** (`// S-HD-1`, in `db/backup.rs`, all in a `TempDir`): `old_schema_is_copied_before_migrating`
  (open_at_version(N-1), add a row, Db::open → backup exists, opens at version N-1 with the row), `new_database_is_not_copied`,
  `current_schema_is_not_copied`, `backup_failure_blocks_migration` (db-backups is a file, so the folder cannot be
  made → error, user_version unchanged), `only_three_backups_are_kept`, `backup_path_is_bound_not_formatted` (a folder
  name with `'` works).
- [x] **Verify:** `cargo test -p ac-core --all-features db::backup`; `npm run check`.

**Review:** the copy is complete with WAL content (VACUUM INTO reads through the connection); nothing runs between
backup and migration that could write. **Benchmark:** t3code copies main/WAL/SHM before a trial migration; ours is one
consistent file.
> NOTE (25/11, CEO): `src-tauri/src/state.rs` needed no change: the startup error already shows the core's message,
> which names the folder (copy failed) or the copy (migration failed). `migrate` takes the path; the in-memory and test
> callers pass `None`. Red: 4 of 7 failed for the stated reason (no copy, open not blocked); the negative tests and
> the prune unit passed before wiring, as they should.

---

### Task M19-T02 (R+U): No telemetry, enforced

**Files:** `crates/ac-core/tests/source_guards.rs` (new), `ui/src/spec.test.tsx` (or a new
`ui/src/noNetwork.test.ts`), `ui/src/features/settings/panes/about/index.tsx`, `ui/src/i18n/settings/hd02.{vi,en}.ts`
(new).

**Depends:** T00.

**Interfaces:**
- `source_guards.rs::network_apis_are_allow_listed`: walks `crates/ac-core/src` and `src-tauri/src` (skipping
  `#[cfg(test)]` modules: the file part after the first `#[cfg(test)]` line, and `tests/`), finds
  `TcpStream::connect`, `TcpListener::bind`, `UdpSocket::bind`, `UdpSocket::connect`, `tokio::net::`, `.connect(tls)`,
  `reqwest`, `ureq`, `hyper`, and compares `(file, pattern)` with an allow-list in the test, each entry with its reason:
  `team/http.rs` loopback tool server; `hosts/ports.rs` loopback port pick; `monitor/info.rs` UDP connect that sends no
  packet (route lookup only); `pgclient/connect.rs` the user's database.
- `noNetwork.test.ts`: scans `ui/src/**/*.{ts,tsx}` outside tests for `fetch(`, `XMLHttpRequest`, `WebSocket`,
  `EventSource`, `sendBeacon`; allow-list: `features/background/firstFrame.ts` (`acbg` scheme only).
- About: one row "Quyền riêng tư" / "Privacy" with the S-HD-2 sentence.

- [x] **Failing tests** (`// S-HD-2`): the two guards (each first proven red by adding a temporary `fetch("https://x")`
  / `TcpStream::connect` line, recorded in the red log), `about_states_no_telemetry` (vi + en).
- [x] **Verify:** `cargo test -p ac-core --all-features --test source_guards`; `npm --prefix ui test -- src/noNetwork.test.ts
  src/features/settings/panes/about`; `npm run check`.

**Benchmark:** t3code shipped telemetry on by default and removed its "no telemetry" line (#4123); ours is a test.
> NOTE (25/11, CEO): the UI guard lives in `ui/src/noNetwork.test.ts`; the About test was added to the existing
> `ui/src/features/settings/AboutSection.test.tsx`. Test-only files are listed in the guard (`testing.rs`,
> `pgclient/test_cluster.rs`, `background/tests.rs`, the fake-agent binary); `#[cfg(test)]` items are skipped by brace
> counting. `UdpSocket::connect` is matched as `.connect(`. A typed method signature `fetch(api: Api, …)` is not a call.
> Red: About text missing; each guard failed on a temporary `fetch("https://…")` / `TcpStream::connect` line (seen by the CEO,
> not kept). Screenshots: Desktop/agent-console-screenshots-25-11/M19/T02.

---

### Task M19-T03 (R): Every process hidden, no symbolic links

**Files:** `crates/ac-core/tests/source_guards.rs`, `docs/RELEASE.md` (clean-account install step).

**Depends:** T02 (same file).

**Interfaces:**
- `process_starts_use_the_helper`: in non-test code of `crates/ac-core/src` and `src-tauri/src`, `Command::new(` may
  appear only in `proc.rs` (the helper) and `CommandBuilder::new(` only in `pty.rs`; `std::process::Command` /
  `tokio::process::Command` imports elsewhere must come with `proc::cmd`. Fails with the file and line.
- `helper_sets_create_no_window`: `proc::cmd` source contains `creation_flags(CREATE_NO_WINDOW)` and
  `CREATE_NO_WINDOW = 0x0800_0000`.
- `no_symbolic_links`: no `symlink_file`, `symlink_dir`, `std::os::windows::fs::symlink`, `mklink /D`, `mklink` without
  `/J`, in non-test code. Junctions (`mklink /J`, S-WT linked paths) stay allowed.
- RELEASE.md: "Install on a clean Windows user account (no Developer Mode, not an administrator); start one Chat and one
  Terminal session; no console window flashes."

- [x] **Failing tests** (`// S-HD-3`): the three guards, each proven red with a temporary offending line.
- [x] **Verify:** `cargo test -p ac-core --all-features --test source_guards`; `npm run check`.

**Benchmark:** t3code flashed 43 `cmd.exe` windows every 5 minutes (#2537) and broke without Developer Mode (#14325).
> NOTE (25/11, CEO): `std::process::Command` as a type stays allowed (callers receive one from `proc::cmd`); only the
> constructor is checked. Link creation is matched as `fs::symlink_file(` / `fs::symlink_dir(` / `fs::symlink(` /
> `CreateSymbolicLink` / a `mklink` without `/J`, so the read-only `is_symlink_dir()` is not a hit; hard links
> (`hosts/sshkey.rs`) need no right and stay allowed. Red: a temporary probe module (`Command::new`, `symlink_file`) and
> `creation_flags(0)` in `proc::cmd` failed all three guards.

---

### Task M19-T04 (R): Bounded stored events

**Files:** `crates/ac-core/src/agents/mod.rs` (`cap_text`, `cap_json`), `agents/claude.rs` (ToolStarted input,
FileChanged diff), `agents/codex.rs` (FileChanged diff, command input).

**Depends:** T00.

**Interfaces:**
```rust
pub const MAX_STORED_VALUE: usize = 64 * 1024;   // bytes, per JSON string value of a tool input
pub const MAX_STORED_DIFF: usize = 512 * 1024;
pub fn cap_text(s: &str, max: usize) -> String;  // cut at a char boundary, then the marker "… [+N]"
pub fn cap_json(v: &Value, max: usize) -> Value; // every string value capped, structure kept
```
- The marker is language-free (`… [+N]`, N = characters left out) because the core has no i18n; the UI shows it as is.

- [x] **Failing tests** (`// S-HD-4`): `cap_text_keeps_char_boundary` (Vietnamese and emoji at the cut),
  `cap_json_keeps_structure`, `claude_write_input_is_capped` (replay a fixture line with a 200 KiB Write content),
  `codex_diff_is_capped`, `small_values_unchanged`.
- [x] **Verify:** `cargo test -p ac-core --all-features agents::`; `npm run check`.

**Review:** no consumer needs the whole input (ledger draft already cuts at 1 700 chars; handoff never reads it).
> NOTE (25/11, CEO): the caps live in `agents/cap.rs` (`cap_text`, `cap_json`, `cap_event`) and run once in
> `SessionService::append_event_after_commit`, the one place a transcript row is written, instead of in claude.rs and
> codex.rs: that also covers team hook events and every other source, and the emitted item is the stored one. The cap is
> not idempotent (a capped value is longer than `max`), so it must stay in that one place. Tests: four units in
> `agents/cap.rs` and `team::tests::chat_stores_a_capped_tool_input` (stored and emitted). Red: 4 of 5 failed with the
> stub (nothing capped, "stored whole").

---

### Task M19-T05 (R+U): App data size and Compact

**Files:** `crates/ac-core/src/storage.rs` (new), `crates/ac-core/src/lib.rs`, `src-tauri/src/commands/system.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/features/settings/panes/advanced/index.tsx`,
`ui/src/features/settings/panes/advanced/AppData.tsx` (new) + test, `ui/src/i18n/settings/hd05.{vi,en}.ts` (new).

**Depends:** T01 (backups folder).

**Interfaces:**
```rust
#[derive(TS)] pub struct StorageInfo { pub db_bytes: u64 /* db + -wal */, pub backups_bytes: u64, pub free_bytes: u64, pub folder: String }
#[derive(TS)] pub struct CompactResult { pub before: u64, pub after: u64 }
storage_info() -> StorageInfo;          // file sizes + GetDiskFreeSpaceExW via the existing monitor disk code
storage_compact() -> CompactResult;     // refuses with code storage_space when free_bytes < db_bytes;
                                        // `PRAGMA wal_checkpoint(TRUNCATE); VACUUM;` under the one connection lock
```
- UI: group "Dữ liệu ứng dụng" with three numbers, **Thu gọn** (busy text "Đang thu gọn…", result "Đã giải phóng {size}"
  or "Không có gì để thu gọn"), **Mở thư mục** (existing `openFolder`). Error `storage_space` translated with the needed
  size.

- [x] **Failing tests** (`// S-HD-5`): core `compact_keeps_every_row`, `compact_shrinks_after_delete`,
  `compact_refused_without_space` (injected free-space reader), `info_counts_wal_and_backups`; UI `app_data_shows_sizes`,
  `compact_shows_freed`, `compact_nothing_to_do`, `compact_space_error_translated`; Fake parity test.
- [x] **Verify:** `cargo test -p ac-core --all-features storage`; `npm --prefix ui test -- src/features/settings/panes/advanced`;
  `npm run check`.

**Benchmark:** t3code's database reached 33 GB in 7 weeks and its fix was a CLI `t3 doctor`; ours is one button.
> NOTE (25/11, CEO): commands `storage_info` / `storage_compact` live in `src-tauri/src/commands/app.rs` next to
> `logs_dir` (they need the core), not system.rs. Free space comes from `admit::free_disk_bytes` (the existing
> GetDiskFreeSpaceExW reader now returns bytes; `free_disk_gb` divides it). Compact runs
> `wal_checkpoint(TRUNCATE); VACUUM; wal_checkpoint(TRUNCATE)` so the log is empty after it. The i18n file is
> `hd05.{vi,en}.ts`; the error text `error.code.storage_space` sits in `st08` with every other code (the typed record
> requires it) and `errorText.test.ts` lists the new code. The Advanced pane description now names app data. Red: core
> 4/4 with stubs; UI 6/6 with the group unmounted. Screenshots: Desktop/agent-console-files/screenshots/25-11/M19/T05.

---

### Task M19-T06 (R): Reading chat images safely

**Files:** `crates/ac-core/src/chat_image.rs` (new), `crates/ac-core/src/files.rs` (`image_mime` becomes `pub(crate)`),
`crates/ac-core/src/agents/mod.rs` (`Attachment::from_path` classifies by content), `crates/ac-core/src/lib.rs`,
`src-tauri/src/commands/sessions.rs`, `src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/ipc/errorText.ts`,
`ui/src/i18n/settings/img.{vi,en}.ts` (new).

**Depends:** T00. **Flags:** security (reads files) → CEO security review.

**Interfaces:**
```rust
#[derive(TS)] pub struct ChatImage { pub mime: String, pub data: String /* base64 */, #[ts(type="number")] pub size: u64 }
chat_image(session_id: String, path: String) -> ChatImage;   // error code image_refused, image_missing
```
- Allowed when all hold: absolute path after `dunce`-free canonicalisation (`std::fs::canonicalize`, then strip `\\?\`);
  regular file (no symlink, no reparse point: reuse `background::open_regular` logic); ≤ 20 MB; `image_mime` is png,
  jpeg, gif or webp; and the canonical path is under the session's worktree, under `<app data>\pasted`, or equal to a path
  the session's transcript names in a `UserMessage.attachments` entry or a `ToolStarted` input `file_path` of a tool
  named `Read`.
- `Attachment::from_path`: image when `image_mime` says so (the extension no longer decides).

- [x] **Failing tests** (`// S-IMG-3`): `worktree_image_allowed`, `pasted_image_allowed`, `transcript_attachment_allowed`,
  `read_tool_path_allowed`, `other_path_refused`, `svg_refused`, `renamed_text_refused` (a `.png` that is text),
  `symlink_refused`, `too_large_refused`, `other_sessions_attachment_refused`; `attachment_classified_by_content`
  (`// S-IMG-1`); Fake parity.
- [x] **Verify:** `cargo test -p ac-core --all-features chat_image`; `npm --prefix ui test -- src/ipc`; `npm run check`.
> NOTE (25/11, CEO): roots are the session's `cwd`, its worktree path and `<data>\pasted` (`chat_image::PASTED_DIR`);
> all are compared after `fs::canonicalize` (the `\?\` form on both sides, so nothing is stripped). A `..` or relative
> path is refused before the disk is touched; a transcript name counts only when absolute. A missing file answers
> `image_missing` only when the session could show that path, else `image_refused` (no probing of other folders).
> `symlink_refused` uses a junction (a file symlink needs rights a standard account lacks). Error codes `ImageRefused`,
> `ImageMissing` added to error.rs; their texts sit in `st08` with every other code, so `img.{vi,en}.ts` is not created
> yet (T07 adds it with its first own string). Two tests changed because content now decides: claude.rs
> `encode_user_keeps_unicode_and_attachments` and chat_send.rs `oversized_image…` now write a real PNG header.
> Red: 8/13 failed with stubs (the refuse-only tests pass on a refuse-all stub by design). Security review: CEO.

---

### Task M19-T07 (U): Thumbnails in the message box

**Files:** `ui/src/features/chat/images/useChatImage.ts` (new, cache), `ui/src/features/chat/images/ImageTile.tsx` (new),
`ui/src/features/chat/Composer.tsx`, `ui/src/features/chat/chat.css`, tests.

**Depends:** T06.

**Interfaces:**
```ts
export function useChatImage(sessionId: string, path: string, visible: boolean): { url?: string; state: "loading" | "ready" | "missing" | "refused" };
// LRU: ≤ 64 entries or 96 MB of decoded base64; entries on screen are pinned; URL.revokeObjectURL on eviction and unmount.
export function ImageTile(props: { sessionId: string; path: string; size: 56 | 80; onOpen(): void; onRemove?(): void }): JSX.Element;
```
- A chip becomes a tile only when `chat_image` answers `ready`; otherwise the existing file chip.

- [x] **Failing tests** (`// S-IMG-1`): `pasted_image_shows_thumbnail`, `non_image_keeps_chip`, `refused_keeps_chip`,
  `remove_from_thumbnail`, `click_opens_viewer`, `cache_evicts_oldest_offscreen` (unit).
- [x] **Verify:** `npm --prefix ui test -- src/features/chat`; `npm run check`. Screenshots.
> NOTE (25/11, CEO): the cache is `ImageCache` in useChatImage.ts (insertion order = recency); a URL is revoked when its
> entry is evicted, not when a tile unmounts, so scrolling back does not ask the core again (the plan's "and unmount"
> read as "the entry becomes evictable"). The click stores the picture in `images/viewer.ts` (`useImageViewer`), which
> T09's dialog reads; until T09 the click opens nothing visible. Outside the listed files: composer.css (`.catts`
> centres a chip beside a 56 px tile), Composer.test.tsx (the queue test ignores the tile's `chatImage` reads),
> ipc/preview.ts (`?scenario=images` for screenshots), fake.chatimage.test.ts (its Windows paths now hold real
> backslashes), img.{vi,en}.ts (new, `img.open`). The remove button uses `--popover` so it is not a new S-BG-4 surface.
> Red: 3/6 with the old Composer (the chip-only tests pass by design). Screenshots: agent-console-files/screenshots/25-11/M19/T07.

---

### Task M19-T08 (U): Images in the transcript

**Files:** `ui/src/features/chat/MessageBubble.tsx`, `ui/src/features/chat/ToolRunGroup.tsx`,
`ui/src/features/chat/Transcript.tsx` (session id down), `ui/src/features/chat/chat.css`, tests.

**Depends:** T07.

**Interfaces:**
- `MessageBubble` attachments: 80 px tiles; gone → chip + "Ảnh không còn".
- `ToolRunGroup`: a finished, ok `Read` row whose `file_path` is an image (by `chat_image`) shows one tile under the row.
- Markdown `img`: `src` that is an absolute Windows path or a relative path (no scheme) → tile up to 384 px via
  `chat_image(session, resolved)`; any `scheme:` (http, https, data, file, blob) → the description only, as today.
- Lazy: one shared `IntersectionObserver` (128 px margin); placeholder keeps the box size.

- [x] **Failing tests** (`// S-IMG-2`): `sent_images_show_tiles`, `missing_image_shows_chip_note`,
  `read_tool_shows_image`, `failed_read_shows_nothing`, `local_markdown_image_shown`, `remote_markdown_image_stays_text`
  (http, https, data), `tiles_keep_size_while_loading`.
- [x] **Verify:** `npm --prefix ui test -- src/features/chat`; `npm run check`. Screenshots.
> NOTE (25/11, CEO): the pictures live in `images/ChatPictures.tsx` (`SentAttachment`, `ReadPicture`, `MarkdownPicture`,
> `localSource`) and the shared observer in `images/useVisible.ts`; MessageBubble, ToolRunGroup and Transcript only pass
> the session id down. ImageTile now pins its entry only while on screen. A name that looks like a picture holds an
> 80 px box while the core answers; any other name stays the chip, so a text file never jumps. react-markdown gets a
> `urlTransform` that keeps an image's address as written (links keep the default), and `localSource` decodes the
> percent-encoding mdast adds (`%5C`). Read tiles show under the group header without opening it. Outside the listed
> files: Transcript.test.tsx (a picture-like name now waits for the core before it is a chip), fake.ts
> (`chatImagesGone`), ipc/preview.ts (`?scenario=images` transcript), img.{vi,en}.ts (`img.gone`). Red: 5/7 with the old
> components (the two "nothing shown" tests pass by design). Screenshots: agent-console-files/screenshots/25-11/M19/T08.

---

### Task M19-T09 (U+R): Image viewer

**Files:** `ui/src/features/chat/images/ImageViewerDialog.tsx` (new) + test, `ui/src/features/files/ImageView.tsx`
(accepts an existing blob URL), `crates/ac-core/src/open.rs` (`reveal_file`, `open_file`), `src-tauri/src/commands/system.rs`,
`src-tauri/src/main.rs`, `ui/src/ipc/{api,tauri,fake}.ts`, `ui/src/i18n/settings/img.{vi,en}.ts`.

**Depends:** T08.

**Interfaces:**
```rust
pub fn reveal_file(path: &Path) -> Result<()>;  // explorer.exe /select,<path> through proc::cmd; path must exist
pub fn open_file(path: &Path) -> Result<()>;    // explorer.exe <path> (default app); refuses a folder or an .exe/.bat/.cmd/.ps1/.lnk
```
- Commands `reveal_file(session_id, path)` and `open_file(session_id, path)` apply the S-IMG-3 allow-list first.
- Dialog: `Modal` with a wide width; ← → over the session's images in transcript order ("3 / 7"); Esc; Ctrl wheel,
  Ctrl + − 0 from `ImageView`; actions Sao chép ảnh (canvas → `ClipboardItem` image/png), Mở bằng ứng dụng mặc định,
  Hiện trong thư mục.

- [x] **Failing tests** (`// S-IMG-4`): `arrows_step_through_session_images`, `escape_closes`, `copy_writes_png`,
  `open_and_reveal_call_core`, `counter_reads_position`; core `reveal_argv_selects_file`, `open_file_refuses_programs`,
  `open_file_refuses_outside_allow_list`.
- [x] **Verify:** `cargo test -p ac-core --all-features open::`; `npm --prefix ui test -- src/features/chat/images`;
  `npm run check`. Screenshots.

**Benchmark:** the reference app's pan/zoom dialog (fit ↔ actual, ← →, Copy as PNG, open/reveal); ours adds the allow-list and keeps
network images off.
> NOTE (25/11, CEO): `open_file` accepts only picture names (png, jpg, jpeg, gif, webp) instead of refusing a list of
> program extensions: picture bytes renamed `.exe` would otherwise run. Both commands call `Core::chat_image_open` /
> `chat_image_reveal`, which run the full S-IMG-3 read first, then `open::open_file` / `reveal_file` (Explorer with
> `raw_arg('/select,"<path>"')`). ← → step through the session's pictures that the transcript has already shown
> (cache state ready), so the viewer never lands on a file chip; arrows are a keydown on the dialog body, and
> ImageView's Ctrl + − 0 get `allowWithOverlay` through its new `inDialog` prop. ImageView also takes an existing
> `url` (not revoked by it). The dialog mounts in ChatView for its own session. Outside the listed files: chat_image.rs
> (the two wrappers and `open_file_refuses_outside_allow_list`), useChatImage.ts (`keyOf` exported, `size` returned),
> ChatView.tsx (mount), chat.css. Red: core 2/3 (the allow-list test passes on a refusing read by design), UI 5/6.
> Screenshots: agent-console-files/screenshots/25-11/M19/T09.

---

### Task M19-T10: Close the milestone

- [x] Every S-HD/S-IMG gap line removed; `node scripts/traceability.mjs --check` green.
- [x] ARCHITECTURE §21 matches what was built; ROADMAP ticked; CEO re-runs `npm run check`.
> NOTE (26/11, CEO): no S-HD/S-IMG gap line is left; ARCHITECTURE §21 now names what was built (cap in
> `append_event_after_commit`, `Core::storage_*`, `chat_image::read(path, roots, named)`, open/reveal wrappers, the UI
> files). `npm run check` re-run by the CEO on this branch.
