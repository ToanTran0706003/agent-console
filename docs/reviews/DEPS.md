# Dependencies: advisories, licenses, bans, sources (18/11/2026)

`cargo deny check` with cargo-deny 0.21.0 and the RustSec advisory database of 18/11/2026, on main `ac2a5c0`. The config
is `deny.toml`. It checks the Windows graph only: the app ships as an NSIS installer and nothing builds it for Linux or
macOS, so the GTK and D-Bus crates in `Cargo.lock` are never compiled.

| Check | Before | After |
|---|---|---|
| advisories | 1 vulnerability, 1 unmaintained (all targets: 5 unmaintained) | ok (chrono ignored, see below) |
| licenses | our two crates "unlicensed" | ok |
| bans | 1 wildcard; 9 duplicate warnings | ok; the same 9 warnings |
| sources | ok (crates.io only, no git dependencies) | ok |

Run it again with `cargo deny check` (install: `cargo install --locked cargo-deny`). It is not part of `npm run check`:
it downloads the advisory database, and an advisory published overnight would turn every gate red.

## Advisories

| Advisory | Crate, path | Verdict | Done |
|---|---|---|---|
| RUSTSEC-2026-0459, CVE-2026-119375: SQLite before 3.54.0 can return uninitialised page-cache memory for a database opened with a `-wal` file of another page size | libsqlite3-sys 0.30.1, bundled SQLite 3.46, via rusqlite 0.32 | Fix. Only a crafted pair of files in the app data folder triggers it, but the upgrade is cheap | rusqlite 0.32.1 → 0.41.1, libsqlite3-sys 0.39.1 (SQLite 3.54.1), rusqlite_migration 1.3.1 → 2.7.0 |
| RUSTSEC-2026-0543: chrono is unmaintained | chrono 0.4.45, ac-core (timestamps) | Keep, ignored in `deny.toml` with its reason. No vulnerability is known | None yet. See "chrono" below |
| RUSTSEC-2024-0370: proc-macro-error is unmaintained | glib-macros, Linux GTK under tao/wry | Not in the Windows graph | None |
| RUSTSEC-2026-0370, -0371, -0372: zvariant, zbus_names, zvariant_derive are unmaintained | zbus under notify-rust (tauri-plugin-notification), Linux | Not in the Windows graph | `rust/soak` removed the plugin, so they leave `Cargo.lock` too |

The upgrade changes no code. rusqlite 0.41 no longer binds `u64`/`usize` by default; its `fallible_uint` feature keeps
the old checked conversion for our two binds (file size, page limit). rusqlite_migration 2 still keeps the schema version
in `PRAGMA user_version`.

Checked: a copy of the E2E app's database, written by the 0.32 build with a 4 MB `-wal` beside it, opens with the new
build. It reports SQLite 3.54.1, `user_version` 11 (no migration ran), 20 sessions, 15 043 transcript rows, and
`integrity_check` ok. All ac-core tests pass.

### chrono

ac-core uses it to write and read timestamps: `ids::now`, `pty`, `usage`, `cleanup`, the idle hook, usage analytics, and
the permission deadline. The replacement would be `time`, which Tauri already brings in (through cookie).

The catch is the text. Rows store these timestamps as RFC 3339 strings, and the session and project lists sort by
`created_at` as text, so a new crate must write exactly the same strings. That includes `Z` versus `+00:00` and the
number of fraction digits.

An "unmaintained" notice alone does not pay for that change. Do it when chrono gets a real advisory, or when a change
touches all those call sites anyway.

## Licenses

The Windows graph uses: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, 0BSD, CC0-1.0, MPL-2.0, Unicode-3.0, Unlicense,
Zlib. `deny.toml` allows exactly these, so a new license fails the check until someone reads it.

- **MPL-2.0** is file-level copyleft. It covers cssparser, selectors and dtoa-short (Tauri's HTML handling) and option-ext
  (under dirs). We ship those crates unmodified, which is fine.
- **Our own crates** had no license field. They are now `publish = false`, and `[licenses.private]` skips them.
- **Not done**: the installer carries no third-party notices. `cargo about` can generate them. This matters before a
  public release, not for internal builds.

## Bans

- **Wildcard**: `ac-core = { path = … }` in the app has no version. `allow-wildcard-paths` accepts that for a private
  crate.
- **Duplicates**, all upstream and warnings only:
  - bitflags 1/2
  - getrandom 0.3/0.4
  - hashbrown ×3
  - indexmap 1/2
  - miniz_oxide 0.8/0.9
  - syn 2/3
  - thiserror and thiserror-impl 1/2
  - winreg 0.10/0.56

  They come from Tauri, tao, wry and their build dependencies. They cost compile time and a little binary size, not
  safety, and none can be removed from our side.

## Sources

Every crate comes from crates.io. There are no git or path dependencies other than ours.

## Database client dependencies (DB-R1, 18/11/2026 evening)

The PostgreSQL client (`docs/design/DB_CLIENT.md`) adds four direct dependencies to ac-core: tokio-postgres 0.7.18
(driver, on the existing tokio runtime), postgres-native-tls 0.5.3 and native-tls 0.2.18 (TLS through SChannel and the
Windows certificate store, no OpenSSL to ship), keyring 3.6.3 with `windows-native` only (Windows Credential Manager for
connection passwords). 44 crates enter `Cargo.lock`, all from crates.io.

`cargo deny check advisories bans licenses sources` on `rust/db-r1`: advisories ok, bans ok, licenses ok (no new
license: MIT / Apache-2.0 / BSD), sources ok. Duplicates 9 → 12, all warnings: base64 (0.22 under postgres-protocol, 0.23
under Tauri's plist), fallible-iterator (0.2 under postgres-protocol, 0.3 under rusqlite), windows-sys (keyring's 0.60 next to
our 0.61).
