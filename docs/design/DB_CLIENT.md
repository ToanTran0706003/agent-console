# Database client (PostgreSQL) — design v1.1

Spec v1.1 by the CEO, 18/11/2026 (from the user's decisions of 14:25 and 15:28). Requirement ids S-DB-1…S-DB-9 are in `docs/product/SPEC.md` §17. Rust: `crates/ac-core/src/pgclient/`.

## 1. Decisions (from the user, 18/11 14:25)
- **Scope v1 = browse + query**, like a light pgAdmin. Connections are **read-only by default**. Writing is a per-connection opt-in: red switch, two-step confirm.
- **PostgreSQL only.**
- **Agents may query, read-only only**, through an app tool, on the connection the user binds to the project. Every agent query is logged and shown.
- Why the user wants it: pgAdmin 4 is heavy (a Python web server plus a browser). Ours lives inside the app, native Rust plus our React UI.

**Not in v1** (log in IDEAS.md if you think one is worth it): editing table data in the grid, DDL dialogs, backup/restore, roles/users, other engines, SSH tunnels, ER diagrams.

## 1b. Light by construction — the user's explicit requirement (18/11 15:28: "phải nhẹ hơn cái gốc, viết bằng Rust")
pgAdmin 4 is a Python web server plus its own browser window. Ours adds neither: the engine is Rust inside the app process, on the existing tokio runtime, and the UI renders in the app's existing WebView.
- **Zero cost until used.** The DB view, CodeMirror and the grid are one lazily loaded chunk (`React.lazy` / dynamic `import()`); the main bundle grows by ≤ 5 KB gzip. The Rust module opens no socket, spawns no task and builds no pool before the user opens a connection. App start time is unchanged (PERF.md start budget, ±5 %).
- **Rust keeps no result rows.** A page is sent to the UI and dropped; the rest waits in the server-side cursor.
- **Compact IPC.** Column metadata once per result, then rows as arrays of nullable strings (no per-row objects with key names), at most 1 000 rows per page.
- **No polling.** Nothing ticks while nothing runs (TCP keep-alive only); idle tab clients close after 10 min.
- **Budgets**, measured on this machine against the ephemeral cluster and written to `docs/reviews/PERF.md` §DB; a miss is a bug to fix before the package merges:

| Measure | Budget |
|---|---|
| DB chunk | ≤ 400 KB gzip |
| Open the DB view (chunk cached) → first paint | ≤ 300 ms |
| Connect + schema tree of a database with 1 000 tables | ≤ 1 s |
| First 1 000 rows on screen after the server answers | ≤ 150 ms |
| Grid scroll with 100 000 loaded rows × 10 columns | 60 fps, no frame > 50 ms |
| Working-set growth (app + WebView) with that result open | ≤ 80 MB; back within 15 MB of the baseline ≤ 60 s after the tab closes |
| Idle 5 min with 3 connections open | < 0.1 % CPU average |

- Do not launch the user's pgAdmin to compare: it would open their saved servers. The report compares architecture only.

## 2. Architecture
- **Rust module** `crates/ac-core/src/pgclient/`. Do not name it `db/`; `db/` is the app's own SQLite.
- **Driver:** `tokio-postgres` with TLS via `postgres-native-tls` (Windows certificate store). sslmode is one of disable / prefer / require / verify-ca / verify-full.
- **Secrets:** a `SecretStore` trait. The real implementation is the `keyring` crate (Windows Credential Manager, target `agent-console:db:<id>`). Tests use an in-memory fake and **never touch the real Credential Manager**.
  - A password is never stored in SQLite or settings.
  - A password is never logged and never sent to the UI after saving; the UI shows "đã lưu" plus a "Đổi" button.
  - "Export diagnostics" redacts connection strings.
- **App SQLite (migration):**
  - `db_connections(id, name, host, port, database, username, sslmode, color, write_enabled, agent_access, created_at, last_used_at)`
  - `db_query_history(id, connection_id, sql, source 'user'|'agent', session_id, started_at, duration_ms, rows, error)`
  - Per-project binding in `ProjectConfig.workflow`: `db_connection_id` (serde default, no migration).
- **Clients:**
  - one small pool for introspection;
  - **one dedicated client per query tab**, so cancel and session state stay per tab; idle tabs close after 10 min; at most 8 clients per connection;
  - a separate pool of at most 2 for agent queries.
- **Dependencies:** install yourselves outside the sandbox (Codex has no network): `tokio-postgres`, `postgres-native-tls`, `native-tls`, `keyring`. MCP: the `rmcp` crate, or a minimal hand-rolled stdio JSON-RPC (your call). UI: `@codemirror/{state,view,commands,language,autocomplete,search,lang-sql}`. Check the licenses with `cargo deny` / the DEPS.md rules.

## 3. Connections (S-DB-1)
- CRUD, plus "Kiểm tra kết nối", which returns the server version or the real error, translated title + raw detail (C5).
- Pasting a `postgres://user@host:port/db?sslmode=…` URI fills the fields; a password in a URI goes to the secret store.
- One color per connection, from 6 swatches. It is shown as a stripe on that connection's tabs, so production and test cannot be confused.
- "Cho phép ghi" switch: red (danger, C8), two-step confirm, and a red "GHI" badge on every tab of that connection.
- "Cho agent truy vấn (chỉ đọc)" switch. If the role is a superuser (`rolsuper`), or holds table write privileges, show a red warning plus a copyable snippet that creates a read-only role (`CREATE ROLE … LOGIN PASSWORD …; GRANT pg_read_all_data TO …;`). The app can only enforce read-only up to what the role can do; least privilege is the strong guarantee, so say that in plain words.

## 4. Schema browser (S-DB-2)
- Tree: server databases → schemas → tables, views, materialized views, functions, sequences.
- Tables load lazily; there is a filter box.
- Opening a table gives a **table tab**:
  - **Dữ liệu**: paged grid. Click a header to sort (ORDER BY), plus a WHERE text filter.
  - **Cấu trúc**: columns (type, nullable, default), indexes, constraints (PK/FK/unique/check), triggers.
  - **DDL**: generated from pg_catalog, read-only editor.
  - Row estimate (`reltuples`) and size (`pg_total_relation_size`).

## 5. Query engine (S-DB-3) — Rust lead decides the mechanism, these invariants are binding
- **Splitting:** a real lexer splits scripts into statements: strings, `E''`, dollar quotes `$tag$…$tag$`, quoted identifiers, `--` and nested `/* */` comments. Each statement is classified by its tokens.
- **Read-only execution** (connection without write, and ALWAYS for agents):
  - run inside `BEGIN READ ONLY`, plus a session-level `default_transaction_read_only = on`, and **always ROLLBACK** at the end;
  - **reject before executing anything** a script that contains, anywhere outside strings and comments:
    - transaction control: BEGIN, START, COMMIT, END, ROLLBACK, ABORT, SAVEPOINT, RELEASE, PREPARE TRANSACTION, COMMIT/ROLLBACK PREPARED;
    - session changes: SET/RESET of transaction or read-only settings, SET SESSION CHARACTERISTICS, RESET ALL, `set_config(`;
    - COPY (TO PROGRAM runs OS commands on the server), CALL, DO.
  - **Agents additionally** cannot call: `pg_terminate_backend`, `pg_cancel_backend`, `pg_reload_conf`, `pg_read_file`, `pg_read_binary_file`, `pg_ls_dir`, `lo_import`, `lo_export`, `dblink*`, `pg_advisory*lock*`, NOTIFY/LISTEN.
- **Write mode** (user only, never for agents):
  - Before a run whose statements are not all reads, show a confirm dialog listing the statement kinds and counts ("UPDATE ×2, DELETE ×1").
  - All statements run in **one transaction** that commits only if every one succeeds.
  - Statements that cannot run in a transaction (VACUUM, CREATE INDEX CONCURRENTLY, …) run alone, each with its own confirm.
- **Limits:**
  - user queries: `statement_timeout` default 5 min (setting), results paged at 1000 rows per fetch ("Tải thêm") through a server-side cursor where possible, other row-returning statements capped at 10 000 buffered rows with a notice;
  - agent queries: 15 s timeout, `lock_timeout` 2 s, at most 500 rows and 256 KB per result.
  - **No transaction stays open on the user's server.** A server-side cursor and its read-only transaction close after 5 min without a fetch, and always when the tab closes or re-runs; a long-open snapshot holds back VACUUM. "Tải thêm" after that says the result expired and offers to run it again. A write run commits or rolls back before it returns.
- **Running a query:**
  - Cancel, using the protocol cancel request, takes effect within 1 s.
  - NOTICEs are shown.
  - Values are rendered as Postgres' text output (what psql shows), with the column type name.
  - Errors keep SQLSTATE, position and hint; the UI highlights the error position in the editor.
- **EXPLAIN:** `EXPLAIN (FORMAT JSON)`. ANALYZE is a toggle; in read-only mode it is safe by construction.
- **History:** every run is written to `db_query_history`, user and agent alike.
- **Export:** CSV or JSON, streamed to a file the user picks, re-running the statement with a cursor and no row cap.
- **Mandatory bypass tests** (red first), against the ephemeral cluster:
  - `COMMIT; DELETE …`
  - `SET default_transaction_read_only = off; …`
  - `SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE`
  - `RESET ALL`
  - `SELECT set_config('default_transaction_read_only','off',false)`
  - `DO $$BEGIN DELETE …; END$$`
  - `COPY t TO PROGRAM …`
  - `/* COMMIT */ SELECT 1` (allowed)
  - `SELECT 'COMMIT'` (allowed)
  - `$x$ ; COMMIT ; $x$` inside a string (allowed)
  - `CREATE TABLE`
  - `SELECT nextval(…)`
  - `SELECT pg_terminate_backend(…)` from an agent
  - mixed case and comments between tokens
  - Every case must leave the database unchanged, which the test proves by re-reading.

## 6. Agent tool (S-DB-4)
- **Delivery:** MCP over stdio, passed per launch.
  - Claude: `--mcp-config` with an extra server entry, never `--strict-mcp-config`.
  - Codex: `-c mcp_servers.<name>.*`.
  - **Never edit the user's global MCP config files.**
  - The stdio server is a bridge, e.g. the app binary in a `--db-bridge` mode or a tiny helper. It forwards calls over a local named pipe to the running app, authenticated by a **random per-session token**, and exits when the pipe closes.
- **Tools:**
  - `db_list_tables(schema?)`: returns `tables` and `truncated: bool`.
  - `db_describe_table(schema?, table)`: `schema` defaults to `public`. Returns `truncated: bool` with the table structure.
  - Metadata tools return up to 500 entries and 256 KB of serialized JSON.
  - `db_query(sql)`: read-only path of section 5 with the agent limits; returns columns, rows, `truncated: bool`, `duration_ms`.
  - Cells are text (`::text` casts), at most 500 rows / 256 KB per call; EXPLAIN is not available to agents.
- **Availability:** the tools exist only when the session's project has a bound connection with "Cho agent truy vấn" on. Without a binding the server is not added at all.
- **Audit:** every call raises an event plus a history row. The transcript renders the tool call as a compact card (SQL, row count, duration, "Mở trong Cơ sở dữ liệu"). The DB view has a "Hoạt động của agent" list.

## 7. UI shell (S-DB-5)
- **Entry points:**
  - sidebar nav item "Cơ sở dữ liệu" (database icon, below "Xem song song");
  - Ctrl K command;
  - one shortcut, registered in the shortcuts registry with no conflicts.
- **Layout:**
  - left panel 280 px (resizable 240–360): connection picker, filter, schema tree;
  - main area: a tab strip (query tabs "Truy vấn 1…", table tabs "public.orders") with a connection color stripe and a "Chỉ đọc" or red "GHI" badge per tab;
  - query tab: CodeMirror editor on top with a resizable split, results below.
- **Results sub-tabs:** Kết quả (n), Thông báo, EXPLAIN (tree with cost/rows/time, most expensive node highlighted), Lịch sử.
- **Status line:** rows · duration · mode.
- **States:**
  - empty, with no connections: "Thêm kết nối PostgreSQL" plus "Dán chuỗi kết nối";
  - loading: skeleton;
  - errors: the shared error component (title, raw detail, Thử lại, Sao chép chi tiết).
- **Shortcuts:** Ctrl+Enter runs the statement at the cursor or the selection; Ctrl+Shift+Enter runs all; Ctrl+. cancels; Ctrl+Shift+E runs EXPLAIN. Rename a tab with F2 or a double-click.

## 8. Editor and results grid (S-DB-6)
- **Editor:** CodeMirror 6 with the PostgreSQL dialect, using the app's mono font, size and theme tokens.
  - Autocomplete from the cached schema: schemas, tables, columns in scope, keywords, functions.
  - Bracket matching, search, comment toggle, error underline at the server's position.
- **Grid:**
  - virtualized rows and columns: 100k rows scroll at 60 fps;
  - headers show name plus type (muted); columns are resizable;
  - NULL is muted; numbers are right-aligned with tabular-nums;
  - long text gets an ellipsis plus an expand panel; JSON is pretty-printed in the panel;
  - cell, row and range selection; Ctrl+C copies TSV;
  - menu: copy as CSV, JSON or Markdown, and "Gửi cho agent…": pick a session, and the SQL plus the first ≤50 rows as a Markdown table go into its composer as an attachment.
- All copy is vi and en, and C1–C10 apply; the scale test covers the new CSS.

## 9. Settings and project binding (S-DB-7, S-DB-8, S-DB-9)
- Settings pane "Cơ sở dữ liệu", group Workflows: default rows per fetch (1000), user statement timeout (5 min), editor font size (follows the terminal setting by default). Agent limits are shown read-only, with the values above.
- Project settings: "Kết nối cho agent" select, default none; on select, show a role warning if the role is unsafe.
- S-DB-9 = the agent audit list and the transcript tool card.

## 10. Testing
- **Ephemeral cluster:** a test helper starts a private cluster: `initdb -D <tempdir> -U ac_test --auth=trust` then `pg_ctl start -o "-p <free port> -c listen_addresses=127.0.0.1"`, and stops and deletes it afterwards.
  - **Portable (the source also runs on VMs, user 15:33):** binaries are discovered in this order: `AC_PG_BIN` → `pg_ctl` on `PATH` → the newest `%ProgramFiles%\PostgreSQL\<ver>\bin`. No hard-coded path. PostgreSQL 18.4 happens to be installed on this machine. The README already documents this order.
  - Tests skip with a message naming `AC_PG_BIN` if none are found.
  - **Never connect to any existing server or database of the user.**
  - One cluster per test binary, not per test; RAM budget.
- **Rust:**
  - lexer and classifier unit tests;
  - bypass tests (section 5);
  - paging, cancel, timeouts, history;
  - bridge tests with a fake MCP client over stdio.
- **UI:** fake.ts and seed scenarios (connections, schema, a 100k-row result, errors), component tests, screenshots light/dark 1440/960 before and after.
- **E2E:** real app, own identifier, against the ephemeral cluster, results in `docs/reviews/E2E_DB.md`.
- **Budgets (§1b):** each package measures the ones it touches in `docs/reviews/PERF.md` §DB: R1 connect + tree and app start; R2 first-page latency and idle CPU; U1 chunk size, main-bundle growth and first paint; U2 grid fps and working set.

## 11. Packages (order and owners)
| Pkg | Owner | Size | Needs | Content |
|---|---|---|---|---|
| DB-R1 | Rust | M | — | module, migration, SecretStore, connect/test/TLS, introspection, cluster harness, CONTRACT |
| DB-U1 | UI | M | R1 contract | view shell + nav + connection dialog + schema tree + table Cấu trúc/DDL |
| DB-R2 | Rust | M/L | R1 | lexer/classifier/guard + bypass tests, write rules, paging, cancel, timeouts, notices, EXPLAIN, history, export, CONTRACT |
| DB-U2 | UI | L | R2 contract | editor + autocomplete, query tabs, grid, copy/export/send-to-agent, EXPLAIN tree, history, table Dữ liệu |
| DB-R3 | Rust | M | R2 | agent bridge + tools + token + binding + audit events + role check, CONTRACT |
| DB-U3 | UI | S/M | R3 contract | settings pane, project binding, agent activity list, transcript tool card |

UI halves start from the posted CONTRACT plus fake.ts and merge after their Rust half is on main. Each package goes through merge.sh, with screenshots for UI packages. **Priority: the DB client comes before the approved IDEAS**; small ideas may fill idle Codex slots.
