//! The SQL script lexer, statement classifier and read-only guard (S-DB-3, docs/design/DB_CLIENT.md §5): what a
//! script is, and whether it may run, decided before anything is sent to a server. Pure text work, no database.
//!
//! The guard rejects syntax it cannot safely read. A harmless script may be refused to keep ambiguous syntax from
//! reaching the server.
//!
//! Run each statement [`check`] returns on its own, as exactly the text `sql[from..to]` (UTF-16 units): that text
//! lexes alone the way it did inside the script.
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What the confirm dialog and the cursor path need to know about a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbStatementKind {
    /// Returns rows and changes nothing: SELECT without INTO or row locks, VALUES, TABLE, SHOW, EXPLAIN without
    /// ANALYZE, a WITH that only reads, a parenthesised SELECT.
    Read,
    /// Everything else; a command this module does not know is a write.
    Write,
    /// Cannot run inside a transaction block (VACUUM, CREATE INDEX CONCURRENTLY, …), so it runs by itself.
    Alone,
}

/// One statement of a script: where it is in the editor and what it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbStatement {
    /// UTF-16 code units of the whole script (how the editor counts), `from` inclusive, `to` exclusive, trimmed of
    /// the whitespace and comments around the statement.
    pub from: u32,
    pub to: u32,
    pub kind: DbStatementKind,
    /// The upper-case command the confirm dialog counts: "SELECT", "UPDATE", "CREATE TABLE", "DROP INDEX", … ("?"
    /// when the statement does not start with a word).
    pub keyword: String,
}

/// Which kind of run a script is checked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbGuard {
    /// A connection without write access: the script runs in a read-only transaction.
    ReadOnly,
    /// An agent: read-only as above, and no side effect beyond the transaction either.
    Agent,
    /// A user on a write-enabled connection: all the statements run in one transaction.
    Write,
}

/// Why `check` refused a script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DbRejectReason {
    /// BEGIN, COMMIT, SAVEPOINT, …: a run is one transaction managed by the app.
    TransactionControl,
    /// A statement that cannot run in a transaction block sits in a script of several statements.
    MustRunAlone,
    Copy,
    Call,
    DoBlock,
    /// A change of the transaction mode, the role or the session (`SET`, `RESET`, `set_config`) in a read-only run.
    SessionChange,
    /// A statement that is not a read, on a read-only connection.
    ReadOnly,
    /// Something an agent may never do: notifications, advisory locks, server files, other connections.
    AgentForbidden,
    /// Syntax the guard cannot read safely.
    Unsupported,
    /// In a read-only run, a call that may have effects a ROLLBACK does not undo.
    OutsideTransaction,
}

/// The first thing `check` found wrong with a script; nothing of it was run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DbRejection {
    /// Index in the statements `split` returns.
    pub statement: u32,
    /// The offending token, in UTF-16 code units of the whole script.
    pub from: u32,
    pub to: u32,
    pub reason: DbRejectReason,
    /// The offending token as written.
    pub token: String,
}

/// The statements of a script, in order. Empty ones (only whitespace and closed comments) are dropped.
pub fn split(sql: &str) -> Vec<DbStatement> {
    let toks = lex(sql, false);
    let mut utf16 = Utf16::new(sql);
    statements(sql, &toks)
        .map(|s| describe(s, &mut utf16))
        .collect()
}

/// Whether the statement can be wrapped in `DECLARE … CURSOR FOR`: a read SELECT, VALUES, TABLE or WITH … SELECT.
pub fn cursor_ok(stmt: &DbStatement) -> bool {
    stmt.kind == DbStatementKind::Read
        && matches!(
            stmt.keyword.as_str(),
            "SELECT" | "VALUES" | "TABLE" | "WITH"
        )
}

/// Whether CommandComplete counts rows changed by the main command of a row-returning statement.
pub(crate) fn affects_rows(sql: &str) -> bool {
    let toks = lex(sql, false);
    let s = Stmt { sql, toks: &toks };
    let first = s.lead();
    let command = if s.is_word(first, "with") {
        let mut at = first + 1;
        at += usize::from(s.is_word(at, "recursive"));
        loop {
            at = after_group(s, at + 1); // CTE name and optional column list
            if !s.is_word(at, "as") {
                return false;
            }
            at += 1;
            at += usize::from(s.is_word(at, "not"));
            at += usize::from(s.is_word(at, "materialized"));
            if !s.is_sym(at, b'(') {
                return false;
            }
            at = after_group(s, at);
            if s.is_word(at, "search") {
                at += 5; // SEARCH { BREADTH | DEPTH } FIRST BY column
                while s.is_sym(at, b',') {
                    at += 2;
                }
                at += 2; // SET sequence_column
            }
            if s.is_word(at, "cycle") {
                at = (at + 1..s.toks.len())
                    .find(|&i| s.is_word(i, "using"))
                    .map_or(s.toks.len(), |i| i + 2); // USING path_column
            }
            if !s.is_sym(at, b',') {
                break at;
            }
            at += 1;
        }
    } else {
        first
    };
    ["insert", "update", "delete", "merge"]
        .iter()
        .any(|word| s.is_word(command, word))
}

fn after_group(s: Stmt, at: usize) -> usize {
    if !s.is_sym(at, b'(') {
        return at;
    }
    let mut depth = 1;
    for i in at + 1..s.toks.len() {
        if s.is_sym(i, b'(') {
            depth += 1;
        } else if s.is_sym(i, b')') {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
    }
    s.toks.len()
}

/// The statements of the script when it may run under `guard`; otherwise the first thing wrong with it. Nothing of
/// a refused script is to be sent to the server.
///
/// The caller must run the script on a session with `standard_conforming_strings = on` and `client_encoding = UTF8`.
/// The engine sets and verifies both.
pub fn check(sql: &str, guard: DbGuard) -> Result<Vec<DbStatement>, DbRejection> {
    const MAX_SCRIPT_UNITS: usize = 1_000_000;
    if sql.encode_utf16().take(MAX_SCRIPT_UNITS + 1).count() > MAX_SCRIPT_UNITS {
        return Err(DbRejection {
            statement: 0,
            from: 0,
            to: 0,
            reason: DbRejectReason::Unsupported,
            token: String::new(),
        });
    }
    let toks = lex(sql, true);
    let mut utf16 = Utf16::new(sql);
    let found: Vec<(Stmt, DbStatement)> = statements(sql, &toks)
        .map(|s| (s, describe(s, &mut utf16)))
        .collect();
    let several = found.len() > 1;
    for (index, (s, described)) in found.iter().enumerate() {
        if let Some((at, reason)) = violation(*s, guard, described.kind, several) {
            let token = s.toks[at];
            return Err(DbRejection {
                statement: u32::try_from(index).unwrap_or(u32::MAX),
                from: utf16.at(token.start),
                to: utf16.at(token.end),
                reason,
                token: s.text(at).to_owned(),
            });
        }
    }
    Ok(found.into_iter().map(|(_, described)| described).collect())
}

/// What `SET` and `RESET` may not touch in a read-only run: the transaction mode and the role (DB_CLIENT.md §5),
/// the client encoding (under a multi-byte one such as SJIS a backslash this lexer took for an escape can be half
/// of a character to the server), string lexing settings, and the statement forms that have no setting name:
/// SET TRANSACTION, SET SESSION CHARACTERISTICS, SET SESSION AUTHORIZATION, RESET ALL, SET NAMES.
const SESSION_NAMES: [&str; 17] = [
    "default_transaction_read_only",
    "transaction_read_only",
    "default_transaction_isolation",
    "transaction_isolation",
    "default_transaction_deferrable",
    "transaction_deferrable",
    "session_authorization",
    "role",
    "client_encoding",
    "standard_conforming_strings",
    "backslash_quote",
    "escape_string_warning",
    "transaction",
    "characteristics",
    "authorization",
    "all",
    "names",
];

/// Server file functions with a specific rejection reason for the agent.
const AGENT_FUNCTIONS: [&str; 3] = ["pg_read_file", "pg_read_binary_file", "pg_ls_dir"];

// read-only built-ins; anything else named pg_* is refused
const PG_READ_PREFIXES: &[&str] = &[
    "pg_get_",
    "pg_stat_get_",
    "pg_size_",
    "pg_is_",
    "pg_has_",
    "pg_column_",
    "pg_input_",
    "pg_index_",
    "pg_indexam_",
    "pg_encoding_",
    "pg_tablespace_",
    "pg_relation_file",
    "pg_identify_object",
    "pg_xact_",
    "pg_snapshot_",
    "pg_last_",
    "pg_control_",
    "pg_walfile_name",
    "pg_split_walfile_name",
    "pg_options_to_table",
    "pg_describe_object",
];
const PG_READ_NAMES: &[&str] = &[
    "pg_typeof",
    "pg_backend_pid",
    "pg_postmaster_start_time",
    "pg_conf_load_time",
    "pg_relation_size",
    "pg_total_relation_size",
    "pg_table_size",
    "pg_indexes_size",
    "pg_database_size",
    "pg_tablespace_size",
    "pg_char_to_encoding",
    "pg_filenode_relation",
    "pg_blocking_pids",
    "pg_safe_snapshot_blocking_pids",
    "pg_listening_channels",
    "pg_notification_queue_usage",
    "pg_my_temp_schema",
    "pg_trigger_depth",
    "pg_jit_available",
    "pg_sleep",
    "pg_sleep_for",
    "pg_sleep_until",
    "pg_current_snapshot",
    "pg_visible_in_snapshot",
    "pg_current_wal_lsn",
    "pg_current_wal_insert_lsn",
    "pg_current_wal_flush_lsn",
    "pg_wal_lsn_diff",
    "pg_settings_get_flags",
    "pg_get_keywords",
    "pg_table_is_visible",
    "pg_type_is_visible",
    "pg_function_is_visible",
    "pg_opclass_is_visible",
    "pg_operator_is_visible",
    "pg_collation_is_visible",
    "pg_conversion_is_visible",
    "pg_statistics_obj_is_visible",
    "pg_ts_config_is_visible",
    "pg_ts_dict_is_visible",
    "pg_ts_parser_is_visible",
    "pg_ts_template_is_visible",
];

/// Words that may sit between CREATE and what it creates.
const CREATE_MODIFIERS: [&str; 11] = [
    "or",
    "replace",
    "temp",
    "temporary",
    "global",
    "local",
    "unlogged",
    "unique",
    "recursive",
    "trusted",
    "procedural",
];

/// Calls where the SQL to execute is hidden in a string.
fn executes_sql_string(name: &str) -> bool {
    name.starts_with("dblink")
        || name.starts_with("crosstab")
        || name.starts_with("connectby")
        || matches!(
            name,
            "query_to_xml"
                | "query_to_xmlschema"
                | "query_to_xml_and_xmlschema"
                | "cursor_to_xml"
                | "cursor_to_xmlschema"
                | "ts_stat"
                | "ts_rewrite"
                | "xpath_table"
        )
}

/// Calls with effects beyond a ROLLBACK. Functions a user's own code calls inside a view or function
/// are out of reach of any lexer: the role's privileges are the real guarantee (DB_CLIENT.md §3).
fn outside_transaction(name: &str) -> bool {
    if name.starts_with("pg_") {
        return !PG_READ_NAMES.contains(&name)
            && !PG_READ_PREFIXES
                .iter()
                .any(|prefix| name.starts_with(prefix));
    }
    name.starts_with("lo_")
        || name.starts_with("binary_upgrade_")
        || name.starts_with("autoprewarm_")
        || name.starts_with("heap_force_")
        || name.starts_with("pldbg_")
        || matches!(
            name,
            "brin_summarize_new_values"
                | "brin_summarize_range"
                | "brin_desummarize_range"
                | "gin_clean_pending_list"
        )
}

/// What is wrong with the statement under `guard`: the index of the offending token and why.
fn violation(
    s: Stmt,
    guard: DbGuard,
    kind: DbStatementKind,
    several: bool,
) -> Option<(usize, DbRejectReason)> {
    use DbRejectReason::{
        AgentForbidden, Call, Copy, DoBlock, MustRunAlone, OutsideTransaction, ReadOnly,
        SessionChange, TransactionControl, Unsupported,
    };
    if let Some(at) = s.toks.iter().enumerate().find_map(|(i, t)| {
        (t.kind == Kind::Unsupported || (guard != DbGuard::Write && s.is_word(i, "uescape")))
            .then_some(i)
    }) {
        return Some((at, Unsupported));
    }
    let f = s.lead().min(s.toks.len() - 1);
    let command = s.word(f).map(str::to_ascii_lowercase).unwrap_or_default();
    let command = command.as_str();
    // only the first word of a statement counts: the END of a CASE is just an END
    if matches!(
        command,
        "begin" | "start" | "commit" | "end" | "rollback" | "abort" | "savepoint" | "release"
    ) || (command == "prepare" && s.is_word(f + 1, "transaction"))
    {
        return Some((f, TransactionControl));
    }
    if guard == DbGuard::Write {
        return (several && kind == DbStatementKind::Alone).then_some((f, MustRunAlone));
    }
    let agent = guard == DbGuard::Agent;
    let ordinary_setting = match command {
        "copy" => return Some((f, Copy)),
        "call" => return Some((f, Call)),
        "do" => return Some((f, DoBlock)),
        "set" | "reset" => {
            let mut at = f + 1;
            while s.is_word(at, "session") || s.is_word(at, "local") {
                at += 1;
            }
            if s.named(at, |name| SESSION_NAMES.contains(&name)) {
                return Some((at, SessionChange));
            }
            if agent {
                return Some((f, SessionChange));
            }
            s.named(at, |_| true)
        }
        // resets the session settings, and cannot run in the read-only transaction block that holds them
        "discard" if s.is_word(f + 1, "all") => return Some((f, SessionChange)),
        _ => false,
    };
    let non_read = kind != DbStatementKind::Read && !ordinary_setting;
    if agent && non_read {
        return Some((f, AgentForbidden));
    }
    // a call of a function: a name, quoted or not, then `(`, anywhere in the statement
    (0..s.toks.len())
        .find_map(|i| {
            if !s.is_sym(i + 1, b'(') {
                None
            } else if s.named(i, |name| name == "set_config") {
                Some((i, SessionChange))
            } else if !non_read && s.named(i, executes_sql_string) {
                Some((i, Unsupported))
            } else if agent && s.named(i, |name| AGENT_FUNCTIONS.contains(&name)) {
                Some((i, AgentForbidden))
            } else if !non_read && s.named(i, outside_transaction) {
                Some((i, OutsideTransaction))
            } else {
                None
            }
        })
        .or(non_read.then_some((f, ReadOnly)))
}

/// The kind and the keyword of a statement.
fn classify(s: Stmt) -> (DbStatementKind, String) {
    use DbStatementKind::{Alone, Read, Write};
    let f = s.lead();
    let Some(first) = s.word(f) else {
        return (Write, "?".to_owned());
    };
    let command = first.to_ascii_lowercase();
    let mut keyword = first.to_ascii_uppercase();
    // CREATE, ALTER and DROP are counted by what they act on: "CREATE TABLE", "DROP INDEX"
    let mut object = None;
    if matches!(command.as_str(), "create" | "alter" | "drop") {
        let mut at = f + 1;
        while s
            .word(at)
            .is_some_and(|w| CREATE_MODIFIERS.iter().any(|m| w.eq_ignore_ascii_case(m)))
        {
            at += 1;
        }
        if let Some(word) = s.word(at) {
            keyword = format!("{keyword} {}", word.to_ascii_uppercase());
            object = Some(word.to_ascii_lowercase());
            let suffix = match object.as_deref() {
                Some("materialized") if s.is_word(at + 1, "view") => " VIEW",
                Some("foreign") if s.is_word(at + 1, "table") => " TABLE",
                Some("foreign") if s.is_word(at + 1, "data") && s.is_word(at + 2, "wrapper") => {
                    " DATA WRAPPER"
                }
                Some("event") if s.is_word(at + 1, "trigger") => " TRIGGER",
                Some("text") if s.is_word(at + 1, "search") => " SEARCH",
                Some("access") if s.is_word(at + 1, "method") => " METHOD",
                _ => "",
            };
            keyword.push_str(suffix);
        }
    }
    // Fail closed: EXPLAIN (ANALYZE FALSE) also counts as a write.
    let analyzes = || (f..s.toks.len()).any(|i| s.named(i, |n| n == "analyze" || n == "analyse"));
    let kind = match command.as_str() {
        "select" | "values" | "table" | "with" if reads_only(s) => Read,
        // after an opening parenthesis only a SELECT is a read
        _ if f > 0 => Write,
        "show" => Read,
        "explain" if !analyzes() => Read,
        _ if runs_alone(s, f, &command, object.as_deref()) => Alone,
        _ => Write,
    };
    (kind, keyword)
}

/// A SELECT-like statement that changes nothing: no data-modifying command anywhere in it (an unquoted column
/// alias named `update` is an accepted false positive), no INTO (it creates a table) and no row lock.
fn reads_only(s: Stmt) -> bool {
    !(0..s.toks.len()).any(|i| {
        ["insert", "update", "delete", "merge", "into"]
            .iter()
            .any(|w| s.is_word(i, w))
            || (s.is_word(i, "for") && (s.is_word(i + 1, "share") || s.is_word(i + 1, "key")))
    })
}

/// Whether PostgreSQL refuses the statement inside a transaction block.
fn runs_alone(s: Stmt, f: usize, command: &str, object: Option<&str>) -> bool {
    let has = |word: &str| (0..s.toks.len()).any(|i| s.is_word(i, word));
    match (command, object) {
        ("vacuum", _) => true,
        ("create" | "drop", Some("database" | "tablespace" | "subscription"))
        | ("alter", Some("system" | "subscription")) => true,
        ("create" | "drop", Some("index")) => has("concurrently"),
        ("alter", Some("table")) => has("detach") && has("concurrently"),
        ("alter", Some("database")) => {
            (f..s.toks.len()).any(|i| s.is_word(i, "set") && s.is_word(i + 1, "tablespace"))
        }
        ("reindex", _) => {
            let at = after_options(s, f + 1);
            has("concurrently")
                || ["schema", "database", "system"]
                    .iter()
                    .any(|w| s.is_word(at, w))
        }
        // CLUSTER with no table
        ("cluster", _) => {
            let at = after_options(s, f + 1);
            let at = if s.is_word(at, "verbose") { at + 1 } else { at };
            at >= s.toks.len()
        }
        ("discard", _) => s.is_word(f + 1, "all"),
        _ => false,
    }
}

/// The index after the parenthesised option list that starts at `at`, if there is one.
fn after_options(s: Stmt, at: usize) -> usize {
    if !s.is_sym(at, b'(') {
        return at;
    }
    (at..s.toks.len())
        .find(|&i| s.is_sym(i, b')'))
        .map_or(s.toks.len(), |close| close + 1)
}

fn describe(s: Stmt, utf16: &mut Utf16) -> DbStatement {
    let (kind, keyword) = classify(s);
    // `statements` yields no statement without a token
    let (first, last) = (s.toks[0], s.toks[s.toks.len() - 1]);
    DbStatement {
        from: utf16.at(first.start),
        to: utf16.at(last.end),
        kind,
        keyword,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// An unquoted identifier or keyword.
    Word,
    /// A `"quoted"` identifier.
    Quoted,
    /// A `U&"quoted"` identifier: its name is spelled with escapes, which are not decoded.
    UQuoted,
    /// A plain single-quoted or dollar-quoted string.
    Str,
    /// A single-quoted E, U&, B or X literal, whose continuation would keep its prefix rules.
    PrefixedStr,
    /// A malformed token or a prefixed literal with a possible continuation.
    Unsupported,
    /// A run of digits.
    Num,
    /// One punctuation character, `;` and `(` included.
    Sym(u8),
}

/// A token: its byte range in the script. Whitespace and closed comments make no token.
#[derive(Clone, Copy)]
struct Tok {
    kind: Kind,
    start: usize,
    end: usize,
}

/// One statement: its tokens (the closing `;` left out) and the script they are cut from.
#[derive(Clone, Copy)]
struct Stmt<'a> {
    sql: &'a str,
    toks: &'a [Tok],
}

impl<'a> Stmt<'a> {
    fn text(&self, i: usize) -> &'a str {
        let token = self.toks[i];
        &self.sql[token.start..token.end]
    }

    /// The text of token `i` when it is an unquoted word.
    fn word(&self, i: usize) -> Option<&'a str> {
        let token = self.toks.get(i).filter(|t| t.kind == Kind::Word)?;
        Some(&self.sql[token.start..token.end])
    }

    fn is_word(&self, i: usize, keyword: &str) -> bool {
        self.word(i)
            .is_some_and(|w| w.eq_ignore_ascii_case(keyword))
    }

    fn is_sym(&self, i: usize, symbol: u8) -> bool {
        self.toks
            .get(i)
            .is_some_and(|t| t.kind == Kind::Sym(symbol))
    }

    /// How many `(` open the statement: the command after them is the statement's command.
    fn lead(&self) -> usize {
        self.toks
            .iter()
            .take_while(|t| t.kind == Kind::Sym(b'('))
            .count()
    }

    /// Whether token `i` is an identifier, quoted or not and in any case, whose lower-case name satisfies `is`.
    /// A `U&"…"` identifier spells its name with escapes that are not decoded, so it counts as every name: a false
    /// positive nobody will meet, instead of a way round the guard.
    fn named(&self, i: usize, is: impl Fn(&str) -> bool) -> bool {
        let Some(token) = self.toks.get(i) else {
            return false;
        };
        let text = &self.sql[token.start..token.end];
        match token.kind {
            Kind::Word => is(&text.to_ascii_lowercase()),
            Kind::Quoted => is(&text.trim_matches('"').to_ascii_lowercase()),
            Kind::UQuoted => true,
            _ => false,
        }
    }
}

/// The non-empty statements: the tokens between top-level semicolons. Parentheses do not matter.
fn statements<'a>(sql: &'a str, toks: &'a [Tok]) -> impl Iterator<Item = Stmt<'a>> {
    toks.split(|t| t.kind == Kind::Sym(b';'))
        .filter(|chunk| !chunk.is_empty())
        .map(move |toks| Stmt { sql, toks })
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn is_ident(c: u8) -> bool {
    is_ident_start(c) || c.is_ascii_digit() || c == b'$'
}

/// The tokens of a script, as PostgreSQL's lexer reads them (plain strings as with `standard_conforming_strings`
/// on). Bytes from 0x80 on belong to names, so every token starts and ends on a character boundary. When guarded,
/// an unclosed token is reported at its opening delimiter and ends the scan.
fn lex(sql: &str, guarded: bool) -> Vec<Tok> {
    let b = sql.as_bytes();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < b.len() {
        i = match trivia_end(b, i) {
            Ok(next) => next,
            Err(open) => {
                toks.push(Tok {
                    kind: Kind::Unsupported,
                    start: open,
                    end: if guarded { open + 2 } else { b.len() },
                });
                break;
            }
        };
        if i == b.len() {
            break;
        }
        let start = i;
        let finish_quote = |end, open, opening_len, kind| match end {
            Some(end) => (start, end, kind),
            None if guarded => (open, open + opening_len, Kind::Unsupported),
            None => (start, b.len(), kind),
        };
        let quoted =
            |open, escapes, kind| finish_quote(quoted_end(b, open, escapes), open, 1, kind);
        let (start, end, mut kind) = match (b[i], b.get(i + 1), b.get(i + 2)) {
            (b'\'', ..) => quoted(i, false, Kind::Str),
            (b'"', ..) => quoted(i, false, Kind::Quoted),
            (b'e' | b'E', Some(b'\''), _) => quoted(i + 1, true, Kind::PrefixedStr),
            (b'b' | b'B' | b'x' | b'X', Some(b'\''), _) => quoted(i + 1, false, Kind::PrefixedStr),
            (b'u' | b'U', Some(b'&'), Some(b'\'')) => quoted(i + 2, false, Kind::PrefixedStr),
            (b'u' | b'U', Some(b'&'), Some(b'"')) => quoted(i + 2, false, Kind::UQuoted),
            (b'$', ..) => match dollar_delimiter(sql, i) {
                Some(delimiter) => {
                    let body = i + delimiter.len();
                    let end = sql[body..]
                        .find(delimiter)
                        .map(|found| body + found + delimiter.len());
                    finish_quote(end, i, delimiter.len(), Kind::Str)
                }
                None => (start, i + 1, Kind::Sym(b'$')),
            },
            (b'0'..=b'9', ..) => {
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                (start, i, Kind::Num)
            }
            (c, ..) if is_ident_start(c) => {
                while i < b.len() && is_ident(b[i]) {
                    i += 1;
                }
                (start, i, Kind::Word)
            }
            (c, ..) if c.is_ascii_control() => (start, i + 1, Kind::Unsupported),
            (c, ..) => (start, i + 1, Kind::Sym(c)),
        };
        if guarded
            && kind == Kind::PrefixedStr
            && trivia_end(b, end).ok().and_then(|next| b.get(next)) == Some(&b'\'')
        {
            kind = Kind::Unsupported;
        }
        toks.push(Tok { kind, start, end });
        if guarded && kind == Kind::Unsupported {
            break;
        }
        i = end;
    }
    toks
}

/// Skip whitespace and comments, including nested block comments. An error points to an unclosed comment.
fn trivia_end(b: &[u8], mut i: usize) -> Result<usize, usize> {
    while let Some(&c) = b.get(i) {
        match c {
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'\x0b' => i += 1,
            b'-' if b.get(i + 1) == Some(&b'-') => {
                while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => i = block_comment_end(b, i).ok_or(i)?,
            _ => break,
        }
    }
    Ok(i)
}

/// The end of the literal or quoted name whose opening quote is at `open`: a doubled quote stays inside it, and with
/// `escapes` (an E string) a backslash takes the byte after it too.
fn quoted_end(b: &[u8], open: usize, escapes: bool) -> Option<usize> {
    let quote = b[open];
    let mut i = open + 1;
    while i < b.len() {
        if escapes && b[i] == b'\\' {
            i += 2;
        } else if b[i] != quote {
            i += 1;
        } else if b.get(i + 1) == Some(&quote) {
            i += 2;
        } else {
            return Some(i + 1);
        }
    }
    None
}

/// The end of the block comment that opens at `open`; comments nest, and `/*/` does not close itself.
fn block_comment_end(b: &[u8], open: usize) -> Option<usize> {
    let mut depth = 1;
    let mut i = open + 2;
    while i + 1 < b.len() {
        match (b[i], b[i + 1]) {
            (b'/', b'*') => {
                depth += 1;
                i += 2;
            }
            (b'*', b'/') => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// The opening delimiter of a dollar-quoted string. The tag may be empty and is case sensitive.
fn dollar_delimiter(sql: &str, at: usize) -> Option<&str> {
    let b = sql.as_bytes();
    let mut open = at + 1;
    if b.get(open).is_some_and(|&c| is_ident_start(c)) {
        while b.get(open).is_some_and(|&c| is_ident(c) && c != b'$') {
            open += 1;
        }
    }
    if b.get(open) != Some(&b'$') {
        return None;
    }
    Some(&sql[at..=open])
}

/// Byte offsets of a script as UTF-16 code-unit offsets (how the editor counts), counted on from where the last
/// lookup stopped: the statements are asked for in order, so the script is counted once and nothing is stored.
struct Utf16<'a> {
    sql: &'a str,
    byte: usize,
    units: usize,
}

impl<'a> Utf16<'a> {
    fn new(sql: &'a str) -> Self {
        Utf16 {
            sql,
            byte: 0,
            units: 0,
        }
    }

    /// The UTF-16 offset of the character boundary `byte`; a lookup before the last one starts over.
    fn at(&mut self, byte: usize) -> u32 {
        if byte < self.byte {
            (self.byte, self.units) = (0, 0);
        }
        self.units += self.sql[self.byte..byte].encode_utf16().count();
        self.byte = byte;
        u32::try_from(self.units).unwrap_or(u32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use DbGuard as G;
    use DbRejectReason as R;
    use DbStatementKind as K;

    // S-DB-3
    #[test]
    fn affected_rows_follow_the_outer_command() {
        for (sql, expected) in [
            ("WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d LIMIT 1", false),
            ("WITH d AS (SELECT 1) DELETE FROM t RETURNING *", true),
            ("WITH update AS (SELECT $$) DELETE ($$), d AS (SELECT 1) TABLE d", false),
            ("WITH d AS (SELECT 1) VALUES (1), (2)", false),
            ("WITH d AS (SELECT 1) (SELECT * FROM d)", false),
            ("WITH RECURSIVE d AS (SELECT 1) /* SELECT */ UpDaTe t SET a = 2", true),
            ("WITH d AS (SELECT 1) INSERT INTO t TABLE d", true),
            ("WITH d AS (SELECT 1) MERGE INTO t USING d ON false WHEN NOT MATCHED THEN INSERT VALUES (1)", true),
            ("WITH RECURSIVE d(a) AS (SELECT 1 UNION ALL SELECT a + 1 FROM d WHERE a < 3) SEARCH DEPTH FIRST BY a SET update CYCLE a SET delete USING insert SELECT * FROM d", false),
            ("WITH d(a) AS NOT MATERIALIZED (SELECT (1)), e AS MATERIALIZED (TABLE d) DELETE FROM t USING e RETURNING t.*", true),
            ("SELECT * FROM t FOR UPDATE", false),
            ("EXPLAIN ANALYZE DELETE FROM t", false),
        ] {
            assert_eq!(affects_rows(sql), expected, "{sql}");
        }
    }

    /// The text of each statement, cut out of the script by its UTF-16 range the way the editor cuts it.
    fn texts(sql: &str) -> Vec<String> {
        let units: Vec<u16> = sql.encode_utf16().collect();
        split(sql)
            .iter()
            .map(|s| String::from_utf16(&units[s.from as usize..s.to as usize]).unwrap())
            .collect()
    }

    fn reason(sql: &str, guard: G) -> Option<R> {
        check(sql, guard).err().map(|rejection| rejection.reason)
    }

    // S-DB-3
    #[test]
    fn hardening_rejects_uescape() {
        let sql =
            r#"select U&"set_config" UESCAPE '!' ('default_transaction_read_only','off',false)"#;
        for guard in [G::ReadOnly, G::Agent] {
            let rejection = check(sql, guard).unwrap_err();
            assert_eq!(rejection.reason, R::Unsupported);
            assert_eq!(rejection.token, "UESCAPE");
            assert_eq!(rejection.from, at_utf16(sql, "UESCAPE"));
            assert_eq!(rejection.to, rejection.from + 7);
            assert!(check(
                r#"SELECT "UESCAPE", 'UESCAPE', $$UESCAPE$$ /* UESCAPE */ -- UESCAPE"#,
                guard,
            )
            .is_ok());
        }
        assert!(check(sql, G::Write).is_ok());
    }

    // S-DB-3
    #[test]
    fn hardening_rejects_changes_to_string_lexing_settings() {
        for sql in [
            "SET standard_conforming_strings TO off",
            r#"SET LOCAL "standard_conforming_strings" = 'off'"#,
            "RESET standard_conforming_strings",
            "select set_config('standard_conforming_strings','off',false)",
            "SET backslash_quote TO off",
            "RESET backslash_quote",
            "SET escape_string_warning TO off",
            "RESET escape_string_warning",
        ] {
            for guard in [G::ReadOnly, G::Agent] {
                assert_eq!(
                    reason(sql, guard),
                    Some(R::SessionChange),
                    "{guard:?}: {sql}"
                );
            }
        }
    }

    // S-DB-3
    #[test]
    fn hardening_rejects_prefixed_string_continuations() {
        for sql in [
            "SELECT E'a'\n'b'",
            "SELECT e'a' /* outer /* nested */ */ -- line\r'b'",
            "SELECT E'a' /* same line */ 'b'",
            "SELECT U&'\\0061'\n'b'",
            "SELECT B'1'\n'0'",
            "SELECT X'A'\n'B'",
        ] {
            for guard in [G::ReadOnly, G::Agent, G::Write] {
                let rejection = check(sql, guard).unwrap_err();
                assert_eq!(rejection.reason, R::Unsupported, "{sql}");
            }
        }
        for guard in [G::ReadOnly, G::Agent, G::Write] {
            assert!(check("SELECT 'a'\n'b'", guard).is_ok());
        }
    }

    // S-DB-3
    #[test]
    fn hardening_stops_before_lexing_the_continued_string() {
        let sql = concat!(r"SELECT E'a\''", "\n", r"'…\' ; COMMIT ; --'");
        for guard in [G::ReadOnly, G::Agent, G::Write] {
            let rejection = check(sql, guard).unwrap_err();
            assert_eq!(rejection.reason, R::Unsupported);
            assert_eq!(rejection.token, r"E'a\''");
        }
        let sql = "SELECT '😀'; SELECT E'a'\n'b'";
        let rejection = check(sql, G::ReadOnly).unwrap_err();
        let from = at_utf16(sql, "E'a'");
        assert_eq!(
            (rejection.statement, rejection.from, rejection.to),
            (1, from, from + 4)
        );
    }

    // S-DB-3
    #[test]
    fn hardening_requires_agent_statements_to_be_reads() {
        for sql in [
            "CREATE RULE r AS ON SELECT TO t DO INSTEAD NOTIFY x",
            "PREPARE p AS SELECT 1; EXECUTE p",
            "(",
        ] {
            assert_eq!(reason(sql, G::Agent), Some(R::AgentForbidden), "{sql}");
        }
    }

    // S-DB-3
    #[test]
    fn hardening_requires_read_only_statements_to_be_reads_or_ordinary_settings() {
        for (sql, token) in [
            ("CREATE TABLE x(a int)", "CREATE"),
            ("SELECT * INTO scratch FROM t", "SELECT"),
            ("PREPARE p AS SELECT 1", "PREPARE"),
            ("EXPLAIN ANALYZE SELECT 1", "EXPLAIN"),
            ("EXECUTE p", "EXECUTE"),
            ("DEALLOCATE ALL", "DEALLOCATE"),
            ("CHECKPOINT", "CHECKPOINT"),
            ("ANALYZE t", "ANALYZE"),
            ("LOAD 'plpgsql'", "LOAD"),
            ("SET", "SET"),
        ] {
            assert_eq!(
                check(sql, G::ReadOnly).map_err(|rejection| (
                    serde_json::to_value(rejection.reason).unwrap(),
                    rejection.token,
                )),
                Err((serde_json::json!("read_only"), token.to_owned())),
                "{sql}"
            );
        }
        for sql in [
            "SET search_path = public, pg_catalog",
            "SET timezone = 'UTC'",
            "RESET work_mem",
        ] {
            assert!(check(sql, G::ReadOnly).is_ok(), "{sql}");
            assert_eq!(reason(sql, G::Agent), Some(R::SessionChange), "{sql}");
        }
    }

    // S-DB-3
    #[test]
    fn hardening_refuses_calls_with_effects_outside_the_transaction() {
        for name in [
            "pg_logical_emit_message",
            "pg_stat_reset",
            "pg_stat_reset_shared",
            "pg_switch_wal",
            "pg_switch_xlog",
            "pg_create_restore_point",
            "pg_create_logical_replication_slot",
            "pg_drop_replication_slot",
            "pg_copy_physical_replication_slot",
            "pg_replication_slot_advance",
            "pg_replication_origin_session_setup",
            "pg_sync_replication_slots",
            "pg_backup_start",
            "pg_backup_stop",
            "pg_start_backup",
            "pg_stop_backup",
            "pg_wal_replay_pause",
            "pg_promote",
            "pg_rotate_logfile",
            "\"pg_reload_conf\"",
            "pg_log_backend_memory_contexts",
            "pg_import_system_collations",
            "pg_restore_relation_stats",
            "pg_clear_attribute_stats",
            "pg_file_write",
            "pg_file_rename",
            "pg_file_unlink",
            "pg_file_sync",
            "lo_import",
            "lo_export",
            "lo_get",
            "brin_summarize_new_values",
            "brin_summarize_range",
            "brin_desummarize_range",
            "gin_clean_pending_list",
            "binary_upgrade_set_next_pg_type_oid",
            "autoprewarm_dump_now",
            "autoprewarm_start_worker",
            "heap_force_kill",
            "heap_force_freeze",
            "pldbg_set_global_breakpoint",
            "pg_advisory_lock",
            "PG_TRY_ADVISORY_LOCK_SHARED",
            "pg_advisory_xact_lock",
            "pg_notify",
            "pg_stat_statements_reset",
            "pg_logical_slot_get_binary_changes",
            "pg_sleep_extra",
        ] {
            let sql = format!("SELECT pg_catalog.{name}/* c */()");
            for guard in [G::ReadOnly, G::Agent] {
                assert_eq!(
                    check(&sql, guard).map_err(|rejection| (rejection.reason, rejection.token)),
                    Err((R::OutsideTransaction, name.to_owned())),
                    "{guard:?}: {sql}"
                );
            }
            assert!(check(&sql, G::Write).is_ok(), "{sql}");
        }
        for (sql, name) in [
            ("SELECT pg_cancel_backend(1)", "pg_cancel_backend"),
            ("SELECT pg_terminate_backend(1)", "pg_terminate_backend"),
            (
                r#"SELECT PG_CATALOG."PG_TERMINATE_BACKEND"(1)"#,
                r#""PG_TERMINATE_BACKEND""#,
            ),
            (
                "SELECT pg_logical_slot_get_changes('s', NULL, NULL)",
                "pg_logical_slot_get_changes",
            ),
            (
                "SELECT pg_log_standby_snapshot()",
                "pg_log_standby_snapshot",
            ),
        ] {
            for guard in [G::ReadOnly, G::Agent] {
                assert_eq!(
                    check(sql, guard).map_err(|rejection| (rejection.reason, rejection.token)),
                    Err((R::OutsideTransaction, name.to_owned())),
                    "{guard:?}: {sql}"
                );
            }
            assert!(check(sql, G::Write).is_ok(), "{sql}");
        }
        for sql in [
            "SELECT pg_read_file('x')",
            "SELECT pg_read_binary_file('x')",
            "SELECT pg_ls_dir('.')",
        ] {
            assert_eq!(
                reason(sql, G::ReadOnly),
                Some(R::OutsideTransaction),
                "{sql}"
            );
            assert_eq!(reason(sql, G::Agent), Some(R::AgentForbidden), "{sql}");
        }
    }

    // S-DB-3
    #[test]
    fn restricted_guards_accept_allowlisted_pg_functions() {
        // One name per prefix, followed by every exact name. Use a fixture suffix where needed to
        // distinguish prefix matching from an exact match. The server corpus checks valid SQL calls.
        for name in [
            "pg_get_viewdef",
            "pg_stat_get_activity",
            "pg_size_pretty",
            "pg_is_in_recovery",
            "pg_has_role",
            "pg_column_size",
            "pg_input_is_valid",
            "pg_index_column_has_property",
            "pg_indexam_has_property",
            "pg_encoding_to_char",
            "pg_tablespace_location",
            "pg_relation_filepath",
            "pg_identify_object_as_address",
            "pg_xact_status",
            "pg_snapshot_xmin",
            "pg_last_wal_replay_lsn",
            "pg_control_system",
            "pg_walfile_name_offset",
            "pg_split_walfile_name_fixture",
            "pg_options_to_table_fixture",
            "pg_describe_object_fixture",
            "pg_typeof",
            "pg_backend_pid",
            "pg_postmaster_start_time",
            "pg_conf_load_time",
            "pg_relation_size",
            "pg_total_relation_size",
            "pg_table_size",
            "pg_indexes_size",
            "pg_database_size",
            "pg_tablespace_size",
            "pg_char_to_encoding",
            "pg_filenode_relation",
            "pg_blocking_pids",
            "pg_safe_snapshot_blocking_pids",
            "pg_listening_channels",
            "pg_notification_queue_usage",
            "pg_my_temp_schema",
            "pg_trigger_depth",
            "pg_jit_available",
            "pg_sleep",
            "pg_sleep_for",
            "pg_sleep_until",
            "pg_current_snapshot",
            "pg_visible_in_snapshot",
            "pg_current_wal_lsn",
            "pg_current_wal_insert_lsn",
            "pg_current_wal_flush_lsn",
            "pg_wal_lsn_diff",
            "pg_settings_get_flags",
            "pg_get_keywords",
            "pg_table_is_visible",
            "pg_type_is_visible",
            "pg_function_is_visible",
            "pg_opclass_is_visible",
            "pg_operator_is_visible",
            "pg_collation_is_visible",
            "pg_conversion_is_visible",
            "pg_statistics_obj_is_visible",
            "pg_ts_config_is_visible",
            "pg_ts_dict_is_visible",
            "pg_ts_parser_is_visible",
            "pg_ts_template_is_visible",
        ] {
            let sql = format!(
                r#"SELECT PG_CATALOG."{}"/* c */()"#,
                name.to_ascii_uppercase()
            );
            for guard in [G::ReadOnly, G::Agent] {
                assert_eq!(check(&sql, guard), Ok(split(&sql)), "{guard:?}: {sql}");
            }
        }
    }

    // S-DB-3
    #[test]
    fn restricted_guards_reject_functions_that_execute_sql_strings() {
        for (name, args) in [
            ("query_to_xml", "'select 1', true, false, ''"),
            ("query_to_xmlschema", "'select 1', true, false, ''"),
            ("query_to_xml_and_xmlschema", "'select 1', true, false, ''"),
            ("cursor_to_xml", "'c', 1, true, false, ''"),
            ("cursor_to_xmlschema", "'c', true, false, ''"),
            ("ts_stat", "'select v from t'"),
            ("ts_rewrite", "''::tsquery, 'select q, r from t'"),
            ("crosstab2", "'select 1'"),
            ("dblink_exec", "'fixture', 'select 1'"),
        ] {
            let sql = format!("SELECT {name}({args})");
            for guard in [G::ReadOnly, G::Agent] {
                assert_eq!(
                    check(&sql, guard).map_err(|rejection| (rejection.reason, rejection.token)),
                    Err((R::Unsupported, name.to_owned())),
                    "{guard:?}: {sql}"
                );
            }
            assert!(check(&sql, G::Write).is_ok(), "{sql}");
        }
    }

    // S-DB-3
    #[test]
    fn every_guard_reports_the_opening_delimiter_of_an_unclosed_token() {
        for (tail, opening) in [
            ("/* abc; SELECT 2", "/*"),
            ("/* outer /* inner */", "/*"),
            ("'ends with ''", "'"),
            (r"E'ends with \", "'"),
            ("U&'a", "'"),
            ("B'1", "'"),
            ("X'A", "'"),
            (r#""ends with """#, r#"""#),
            (r#"U&"name"#, r#"""#),
            ("$$", "$$"),
            ("$việt$ abc; SELECT 2 $VIỆT$", "$việt$"),
        ] {
            let sql = format!("SELECT 1; SELECT /* 😀 */ {tail}");
            let from = at_utf16(&sql, tail) + at_utf16(tail, opening);
            let to = from + opening.encode_utf16().count() as u32;
            for guard in [G::ReadOnly, G::Agent, G::Write] {
                assert_eq!(
                    check(&sql, guard),
                    Err(DbRejection {
                        statement: 1,
                        from,
                        to,
                        reason: R::Unsupported,
                        token: opening.to_owned(),
                    }),
                    "{guard:?}: {sql}"
                );
                assert_eq!(reason(tail, guard), Some(R::Unsupported), "{tail:?}");
            }
        }
    }

    // S-DB-3
    #[test]
    fn hardening_uses_postgresql_whitespace() {
        let whitespace = [' ', '\t', '\n', '\r', '\u{c}', '\u{b}'];
        for gap in whitespace {
            let sql = format!("{gap}SELECT{gap}1{gap}");
            assert_eq!(texts(&sql), [format!("SELECT{gap}1")]);
            assert!(check(&sql, G::ReadOnly).is_ok(), "{sql:?}");
        }
        for byte in (0..=0x1f).chain([0x7f]) {
            let c = char::from(byte);
            if whitespace.contains(&c) {
                continue;
            }
            let sql = format!("SELECT '😀'{c}; SELECT 1");
            for guard in [G::ReadOnly, G::Agent, G::Write] {
                assert_eq!(
                    check(&sql, guard).map_err(|rejection| (
                        rejection.reason,
                        rejection.token,
                        rejection.from,
                        rejection.to,
                    )),
                    Err((R::Unsupported, c.to_string(), 11, 12)),
                    "{guard:?}: {sql:?}"
                );
            }
            let sql = format!("SELECT '{c}', \"{c}\" /* {c} */ -- {c}\r; SELECT 1");
            assert_eq!(check(&sql, G::ReadOnly).unwrap().len(), 2, "{sql:?}");
        }
        assert_eq!(
            texts("-- c\u{b}\u{c} still a comment\rSELECT 1"),
            ["SELECT 1"]
        );
    }

    // S-DB-3
    #[test]
    fn hardening_caps_the_script_in_utf16_units() {
        let at_limit = format!("--{}", "😀".repeat(499_999));
        assert_eq!(check(&at_limit, G::Write), Ok(vec![]));
        let over_limit = format!("{at_limit}x");
        for guard in [G::ReadOnly, G::Agent, G::Write] {
            let rejection = check(&over_limit, guard).unwrap_err();
            assert_eq!(rejection.reason, R::Unsupported);
            assert_eq!(
                (rejection.from, rejection.to, rejection.token.as_str()),
                (0, 0, "")
            );
        }
    }

    // S-DB-3
    #[test]
    fn hardening_labels_multiword_object_types() {
        for (sql, label) in [
            ("DROP MATERIALIZED VIEW v", "DROP MATERIALIZED VIEW"),
            (
                "CREATE FOREIGN TABLE t (a int) SERVER s",
                "CREATE FOREIGN TABLE",
            ),
            (
                "CREATE EVENT /* c */ TRIGGER tr ON ddl_command_start",
                "CREATE EVENT TRIGGER",
            ),
            ("CREATE TEXT SEARCH CONFIGURATION cfg", "CREATE TEXT SEARCH"),
            (
                "CREATE ACCESS METHOD m TYPE INDEX HANDLER h",
                "CREATE ACCESS METHOD",
            ),
            (
                "CREATE FOREIGN DATA WRAPPER w",
                "CREATE FOREIGN DATA WRAPPER",
            ),
        ] {
            assert_eq!(split(sql)[0].keyword, label, "{sql}");
        }
    }

    // S-DB-3
    #[test]
    fn splits_at_top_level_semicolons() {
        assert_eq!(
            texts("SELECT 1; SELECT 2;\n  UPDATE t SET a = 1"),
            ["SELECT 1", "SELECT 2", "UPDATE t SET a = 1"]
        );
        let one = split("SELECT 1");
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].from, one[0].to), (0, 8));
        let two = split("SELECT 1;SELECT 22");
        assert_eq!(
            two.iter().map(|s| (s.from, s.to)).collect::<Vec<_>>(),
            [(0, 8), (9, 18)]
        );
        // parentheses do not hide a semicolon, and a Windows script splits like any other
        assert_eq!(texts("SELECT (1; 2)"), ["SELECT (1", "2)"]);
        assert_eq!(
            texts("SELECT 1;\r\nSELECT 2;\r\n"),
            ["SELECT 1", "SELECT 2"]
        );
    }

    // S-DB-3
    #[test]
    fn a_big_script_is_split_and_checked_in_linear_time() {
        const LINE: &str = "INSERT INTO t VALUES ('Việt 😀');\n";
        let line = LINE.encode_utf16().count();
        let count = 1_000_000 / line;
        let sql = LINE.repeat(count);
        let started = std::time::Instant::now();
        let found = check(&sql, G::Write).unwrap();
        // a lookup that counted from the start of the script for each statement would take minutes
        assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
        assert_eq!(found.len(), count);
        assert_eq!(found[count - 1].from as usize, (count - 1) * line);
        assert_eq!(found[count - 1].to as usize, count * line - 2);
        assert!(found
            .iter()
            .all(|s| s.kind == K::Write && s.keyword == "INSERT"));
    }

    // S-DB-3
    #[test]
    fn drops_empty_statements() {
        for sql in [
            "",
            "   \n\t ",
            ";",
            ";;; ;",
            "-- only a comment",
            "/* a */ -- b\n /* c */",
            "; /* x */ ; -- y\n;",
        ] {
            assert!(split(sql).is_empty(), "{sql:?}");
            assert_eq!(check(sql, G::ReadOnly), Ok(vec![]), "{sql:?}");
        }
        assert_eq!(texts("; ;SELECT 1;; ;"), ["SELECT 1"]);
    }

    // S-DB-3
    #[test]
    fn trims_whitespace_and_comments_around_a_statement() {
        assert_eq!(
            texts("  /* a */ SELECT 1 -- b\n ; -- c\n SELECT 2 /* d */ "),
            ["SELECT 1", "SELECT 2"]
        );
        assert_eq!(
            texts("SELECT /* in */ 1 -- in\n + 2"),
            ["SELECT /* in */ 1 -- in\n + 2"]
        );
    }

    // S-DB-3
    #[test]
    fn a_semicolon_inside_any_string_literal_does_not_split() {
        for sql in [
            "SELECT 'a;b'",
            "SELECT 'a'';b'",
            r"SELECT E'it\'s; x'",
            r"SELECT e'it\'s; x'",
            r"SELECT E'a\\;b'",
            r"SELECT E'a\\\';b'",
            "SELECT U&'d\\0061t;a'",
            "SELECT u&'a;b' UESCAPE '!'",
            "SELECT B'10;01'",
            "SELECT b'1;'",
            "SELECT X'1F;A'",
            "SELECT x'1;'",
            "SELECT 'a'\n'b;c'",
            "SELECT 'a;' 'b;'",
            "SELECT E'a;' || U&'b;'",
            "SELECT '''; ''' ",
            "SELECT 'é;😀;ệ'",
        ] {
            assert_eq!(
                texts(&format!("{sql}; SELECT 2")),
                [sql.trim_end(), "SELECT 2"],
                "{sql}"
            );
        }
    }

    // S-DB-3
    #[test]
    fn backslash_escapes_only_in_e_strings() {
        // E'..': \\ is a backslash, so the quote after it closes the string and the semicolon splits
        assert_eq!(
            texts(r"SELECT e'a\\'; SELECT 2"),
            [r"SELECT e'a\\'", "SELECT 2"]
        );
        // a plain string has no backslash escape (standard_conforming_strings): the quote after \ closes it
        assert_eq!(
            texts(r"SELECT 'a\'; SELECT 2"),
            [r"SELECT 'a\'", "SELECT 2"]
        );
        // a U& string neither
        assert_eq!(
            texts(r"SELECT U&'a\'; SELECT 2"),
            [r"SELECT U&'a\'", "SELECT 2"]
        );
        // a prefix letter that ends a longer name is not an E prefix
        assert_eq!(
            texts(r"SELECT name'a\'; SELECT 2"),
            [r"SELECT name'a\'", "SELECT 2"]
        );
        assert_eq!(
            texts(r"SELECT E'a\'b'; SELECT 2"),
            [r"SELECT E'a\'b'", "SELECT 2"]
        );
        // E 'x' (a space) is a name and a plain string
        assert_eq!(
            texts(r"SELECT E 'a\'; SELECT 2"),
            [r"SELECT E 'a\'", "SELECT 2"]
        );
    }

    // S-DB-3
    #[test]
    fn a_semicolon_inside_a_dollar_quote_does_not_split() {
        for sql in [
            "SELECT $$a;b$$",
            "SELECT $tag$ a; $$ b; $tag$",
            "SELECT $x$ ; COMMIT ; $x$",
            "SELECT $é$ ; $é$",
            "SELECT $a1_$ ; $a1_$",
            "DO $$BEGIN DELETE FROM t; END$$",
            "SELECT $a$ x $b$ ; $a$",
            "SELECT $A$ ; $a$ ; $A$",
            "SELECT $$$$",
            "SELECT $a$$a$",
            "SELECT 1$$ ; $$",
        ] {
            assert_eq!(
                texts(&format!("{sql}; SELECT 2")),
                [sql, "SELECT 2"],
                "{sql}"
            );
        }
    }

    // S-DB-3
    #[test]
    fn a_parameter_or_a_dollar_in_a_name_is_not_a_dollar_quote() {
        for (sql, expected) in [
            ("SELECT $1; SELECT $2", vec!["SELECT $1", "SELECT $2"]),
            (
                "SELECT $1, $2 ; SELECT 3",
                vec!["SELECT $1, $2", "SELECT 3"],
            ),
            ("SELECT a$$b; SELECT 2", vec!["SELECT a$$b", "SELECT 2"]),
            ("SELECT a$b$; SELECT 2", vec!["SELECT a$b$", "SELECT 2"]),
            ("SELECT $ ; SELECT 2", vec!["SELECT $", "SELECT 2"]),
            ("SELECT $a b; SELECT 2", vec!["SELECT $a b", "SELECT 2"]),
            ("SELECT $1$ ; SELECT 2", vec!["SELECT $1$", "SELECT 2"]),
            ("SELECT$$ ; SELECT 2", vec!["SELECT$$", "SELECT 2"]),
        ] {
            assert_eq!(texts(sql), expected, "{sql}");
        }
    }

    // S-DB-3
    #[test]
    fn a_semicolon_inside_a_quoted_identifier_does_not_split() {
        for sql in [
            r#"SELECT "a;b" FROM t"#,
            r#"SELECT "a;""b;" FROM t"#,
            r#"SELECT U&"d\0061t;a" FROM t"#,
            r#"SELECT "é;ệ" FROM t"#,
            r#"SELECT "" FROM t"#,
        ] {
            assert_eq!(
                texts(&format!("{sql}; SELECT 2")),
                [sql, "SELECT 2"],
                "{sql}"
            );
        }
    }

    // S-DB-3
    #[test]
    fn block_comments_nest_and_line_comments_end_at_cr_or_lf() {
        for (sql, expected) in [
            (
                "/* a /* b */ ; c */ SELECT 1; SELECT 2",
                vec!["SELECT 1", "SELECT 2"],
            ),
            (
                "SELECT 1 /* ; /* ; */ ; */ ; SELECT 2",
                vec!["SELECT 1", "SELECT 2"],
            ),
            // /*/ opens a comment but does not close it
            ("/*/ ; */ SELECT 1; SELECT 2", vec!["SELECT 1", "SELECT 2"]),
            ("SELECT 1 /**/; SELECT 2", vec!["SELECT 1", "SELECT 2"]),
            ("SELECT 1 /***/; SELECT 2", vec!["SELECT 1", "SELECT 2"]),
            ("SELECT 1 /* a **/; SELECT 2", vec!["SELECT 1", "SELECT 2"]),
            // -- and /* inside a string or a line comment start nothing
            ("SELECT '--'; SELECT 2", vec!["SELECT '--'", "SELECT 2"]),
            (
                "SELECT '/*'; SELECT 2 /* x */",
                vec!["SELECT '/*'", "SELECT 2"],
            ),
            ("SELECT 1 -- /*\n; SELECT 2", vec!["SELECT 1", "SELECT 2"]),
            // a comment starts inside a run of operator characters
            ("SELECT 1 +--x\n; SELECT 2", vec!["SELECT 1 +", "SELECT 2"]),
            ("SELECT 1 =/* ; */ 2", vec!["SELECT 1 =/* ; */ 2"]),
            // a CR alone ends a line comment, as in PostgreSQL
            ("-- x\rCOMMIT; SELECT 2", vec!["COMMIT", "SELECT 2"]),
            ("-- x\nCOMMIT; SELECT 2", vec!["COMMIT", "SELECT 2"]),
        ] {
            assert_eq!(texts(sql), expected, "{sql:?}");
        }
    }

    // S-DB-3
    #[test]
    fn an_unterminated_token_takes_the_rest_of_the_script() {
        for (sql, first) in [
            ("SELECT 'abc; SELECT 2", "SELECT 'abc; SELECT 2"),
            (r"SELECT E'abc\'; SELECT 2", r"SELECT E'abc\'; SELECT 2"),
            ("SELECT U&'abc; SELECT 2", "SELECT U&'abc; SELECT 2"),
            (r#"SELECT "abc; SELECT 2"#, r#"SELECT "abc; SELECT 2"#),
            (r#"SELECT U&"abc; SELECT 2"#, r#"SELECT U&"abc; SELECT 2"#),
            ("SELECT $a$ abc; SELECT 2", "SELECT $a$ abc; SELECT 2"),
            ("SELECT $$", "SELECT $$"),
            ("SELECT 1 /* abc; SELECT 2", "SELECT 1 /* abc; SELECT 2"),
            (
                "SELECT 1 /* a /* b */ ; SELECT 2",
                "SELECT 1 /* a /* b */ ; SELECT 2",
            ),
            ("SELECT 1 -- abc; SELECT 2", "SELECT 1"),
            ("SELECT 'a\\", "SELECT 'a\\"),
            ("SELECT E'a\\", "SELECT E'a\\"),
        ] {
            assert_eq!(texts(sql), [first], "{sql:?}");
        }
        assert_eq!(texts("SELECT 1; SELECT 'x"), ["SELECT 1", "SELECT 'x"]);
    }

    // S-DB-3
    #[test]
    fn ranges_count_utf16_code_units() {
        // the emoji is 2 UTF-16 units but 4 bytes: the editor counts units
        let sql = "-- 😀\nSELECT 1";
        let found = split(sql);
        assert_eq!((found[0].from, found[0].to), (6, 14));

        let sql = "-- Tiếng Việt 😀 ệ\nSELECT 'ệ😀' ; /* 😀 */ select 2 -- ✓";
        assert_eq!(texts(sql), ["SELECT 'ệ😀'", "select 2"]);
        let units = |text: &str| text.encode_utf16().count() as u32;
        let found = split(sql);
        let from = units("-- Tiếng Việt 😀 ệ\n");
        assert_eq!(found[0].from, from);
        assert_eq!(found[0].to, from + units("SELECT 'ệ😀'"));
        let from = units("-- Tiếng Việt 😀 ệ\nSELECT 'ệ😀' ; /* 😀 */ ");
        assert_eq!(found[1].from, from);
        assert_eq!(found[1].to, from + units("select 2"));
        // a statement made of non-ASCII letters is a name, not whitespace
        assert_eq!(texts("ệ; 😀"), ["ệ", "😀"]);
    }

    fn assert_kinds(cases: &[(&str, K, &str, bool)]) {
        for &(sql, kind, keyword, cursor) in cases {
            let found = split(sql);
            assert_eq!(found.len(), 1, "{sql}");
            assert_eq!(
                (
                    found[0].kind,
                    found[0].keyword.as_str(),
                    cursor_ok(&found[0])
                ),
                (kind, keyword, cursor),
                "{sql}"
            );
        }
    }

    // S-DB-3
    #[test]
    fn classifies_reads_and_which_of_them_can_be_a_cursor() {
        assert_kinds(&[
            ("SELECT 1", K::Read, "SELECT", true),
            ("select * from t", K::Read, "SELECT", true),
            (
                r#"select * from t where a = 'update' and "insert" = 1"#,
                K::Read,
                "SELECT",
                true,
            ),
            (
                "SELECT update_time, deleted_at, into_x FROM t",
                K::Read,
                "SELECT",
                true,
            ),
            ("VALUES (1), (2)", K::Read, "VALUES", true),
            ("TABLE t", K::Read, "TABLE", true),
            ("(SELECT 1)", K::Read, "SELECT", true),
            ("((SELECT 1)) UNION (SELECT 2)", K::Read, "SELECT", true),
            (
                "WITH c AS (SELECT 1) SELECT * FROM c",
                K::Read,
                "WITH",
                true,
            ),
            (
                "WITH RECURSIVE r(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM r WHERE n < 3) SELECT * FROM r",
                K::Read,
                "WITH",
                true,
            ),
            ("SHOW work_mem", K::Read, "SHOW", false),
            ("EXPLAIN SELECT 1", K::Read, "EXPLAIN", false),
            (
                "EXPLAIN (FORMAT JSON, COSTS off) SELECT 1",
                K::Read,
                "EXPLAIN",
                false,
            ),
            // not analysed: nothing runs
            ("EXPLAIN DELETE FROM t", K::Read, "EXPLAIN", false),
        ]);
    }

    // S-DB-3
    #[test]
    fn classifies_everything_that_is_not_clearly_a_read_as_a_write() {
        assert_kinds(&[
            ("INSERT INTO t VALUES (1)", K::Write, "INSERT", false),
            ("update t set a = 1", K::Write, "UPDATE", false),
            ("DELETE FROM t", K::Write, "DELETE", false),
            (
                "MERGE INTO t USING s ON true WHEN MATCHED THEN DELETE",
                K::Write,
                "MERGE",
                false,
            ),
            ("TRUNCATE t", K::Write, "TRUNCATE", false),
            ("SELECT * INTO new FROM t", K::Write, "SELECT", false),
            ("SELECT * FROM t FOR UPDATE", K::Write, "SELECT", false),
            (
                "SELECT * FROM t FOR NO KEY UPDATE",
                K::Write,
                "SELECT",
                false,
            ),
            ("SELECT * FROM t FOR SHARE", K::Write, "SELECT", false),
            ("SELECT * FROM t FOR KEY SHARE", K::Write, "SELECT", false),
            (
                "WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d",
                K::Write,
                "WITH",
                false,
            ),
            (
                "WITH u AS (UPDATE t SET a = 1 RETURNING *) SELECT * FROM u",
                K::Write,
                "WITH",
                false,
            ),
            (
                "WITH i AS (INSERT INTO t VALUES (1) RETURNING *) SELECT * FROM i",
                K::Write,
                "WITH",
                false,
            ),
            (
                "WITH m AS (MERGE INTO t USING s ON true WHEN MATCHED THEN DELETE RETURNING *) SELECT * FROM m",
                K::Write,
                "WITH",
                false,
            ),
            (
                "WITH c AS (SELECT 1) INSERT INTO t SELECT * FROM c",
                K::Write,
                "WITH",
                false,
            ),
            (
                "(WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d)",
                K::Write,
                "WITH",
                false,
            ),
            ("(DELETE FROM t)", K::Write, "DELETE", false),
            ("EXPLAIN ANALYZE DELETE FROM t", K::Write, "EXPLAIN", false),
            ("EXPLAIN ANALYSE SELECT 1", K::Write, "EXPLAIN", false),
            ("EXPLAIN (ANALYZE) SELECT 1", K::Write, "EXPLAIN", false),
            (
                "EXPLAIN (VERBOSE, analyze true) SELECT 1",
                K::Write,
                "EXPLAIN",
                false,
            ),
            (
                r#"EXPLAIN ("Analyze") DELETE FROM t"#,
                K::Write,
                "EXPLAIN",
                false,
            ),
            (
                r#"EXPLAIN (U&"\0061nalyze") DELETE FROM t"#,
                K::Write,
                "EXPLAIN",
                false,
            ),
            ("CREATE TABLE x(a int)", K::Write, "CREATE TABLE", false),
            (
                "create or replace view v as select 1",
                K::Write,
                "CREATE VIEW",
                false,
            ),
            (
                "CREATE UNIQUE INDEX i ON t (a)",
                K::Write,
                "CREATE INDEX",
                false,
            ),
            ("CREATE INDEX i ON t (a)", K::Write, "CREATE INDEX", false),
            (
                "CREATE TEMP TABLE x (a int)",
                K::Write,
                "CREATE TABLE",
                false,
            ),
            (
                "CREATE GLOBAL TEMPORARY TABLE x (a int)",
                K::Write,
                "CREATE TABLE",
                false,
            ),
            (
                "CREATE FUNCTION f() RETURNS int LANGUAGE sql AS $$ SELECT 1 $$",
                K::Write,
                "CREATE FUNCTION",
                false,
            ),
            ("CREATE", K::Write, "CREATE", false),
            (
                "ALTER TABLE t ADD COLUMN b int",
                K::Write,
                "ALTER TABLE",
                false,
            ),
            ("DROP INDEX i", K::Write, "DROP INDEX", false),
            ("drop table if exists t", K::Write, "DROP TABLE", false),
            ("SET search_path = public", K::Write, "SET", false),
            ("ANALYZE t", K::Write, "ANALYZE", false),
            ("COPY t TO STDOUT", K::Write, "COPY", false),
            ("CALL p()", K::Write, "CALL", false),
            ("DO $$ BEGIN END $$", K::Write, "DO", false),
            ("BEGIN", K::Write, "BEGIN", false),
            ("LISTEN x", K::Write, "LISTEN", false),
            ("REINDEX TABLE t", K::Write, "REINDEX", false),
            ("REINDEX INDEX i", K::Write, "REINDEX", false),
            ("CLUSTER t USING i", K::Write, "CLUSTER", false),
            ("CLUSTER (VERBOSE) t", K::Write, "CLUSTER", false),
            ("DISCARD TEMP", K::Write, "DISCARD", false),
            (
                "ALTER TABLE t DETACH PARTITION p",
                K::Write,
                "ALTER TABLE",
                false,
            ),
            (
                "ALTER DATABASE d SET work_mem = '1MB'",
                K::Write,
                "ALTER DATABASE",
                false,
            ),
            ("FROBNICATE t", K::Write, "FROBNICATE", false),
            ("1 + 1", K::Write, "?", false),
            ("'x'", K::Write, "?", false),
            ("*", K::Write, "?", false),
            ("(", K::Write, "?", false),
            ("(SHOW work_mem)", K::Write, "SHOW", false),
        ]);
    }

    // S-DB-3
    #[test]
    fn classifies_what_cannot_run_in_a_transaction_block_as_alone() {
        assert_kinds(&[
            ("VACUUM t", K::Alone, "VACUUM", false),
            ("vacuum (analyze, verbose)", K::Alone, "VACUUM", false),
            ("CREATE DATABASE d", K::Alone, "CREATE DATABASE", false),
            ("DROP DATABASE d", K::Alone, "DROP DATABASE", false),
            (
                "DROP DATABASE IF EXISTS d WITH (FORCE)",
                K::Alone,
                "DROP DATABASE",
                false,
            ),
            (
                "CREATE TABLESPACE s LOCATION '/x'",
                K::Alone,
                "CREATE TABLESPACE",
                false,
            ),
            ("DROP TABLESPACE s", K::Alone, "DROP TABLESPACE", false),
            (
                "ALTER SYSTEM SET work_mem = '1MB'",
                K::Alone,
                "ALTER SYSTEM",
                false,
            ),
            ("ALTER SYSTEM RESET ALL", K::Alone, "ALTER SYSTEM", false),
            (
                "CREATE INDEX CONCURRENTLY i ON t (a)",
                K::Alone,
                "CREATE INDEX",
                false,
            ),
            (
                "CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS i ON t (a)",
                K::Alone,
                "CREATE INDEX",
                false,
            ),
            ("DROP INDEX CONCURRENTLY i", K::Alone, "DROP INDEX", false),
            ("REINDEX INDEX CONCURRENTLY i", K::Alone, "REINDEX", false),
            (
                "REINDEX (VERBOSE) TABLE CONCURRENTLY t",
                K::Alone,
                "REINDEX",
                false,
            ),
            ("REINDEX SCHEMA public", K::Alone, "REINDEX", false),
            ("REINDEX DATABASE d", K::Alone, "REINDEX", false),
            ("REINDEX SYSTEM d", K::Alone, "REINDEX", false),
            ("REINDEX (VERBOSE) DATABASE d", K::Alone, "REINDEX", false),
            ("CLUSTER", K::Alone, "CLUSTER", false),
            ("CLUSTER VERBOSE", K::Alone, "CLUSTER", false),
            ("CLUSTER (VERBOSE)", K::Alone, "CLUSTER", false),
            ("DISCARD ALL", K::Alone, "DISCARD", false),
            (
                "CREATE SUBSCRIPTION s CONNECTION 'x' PUBLICATION p",
                K::Alone,
                "CREATE SUBSCRIPTION",
                false,
            ),
            (
                "ALTER SUBSCRIPTION s ENABLE",
                K::Alone,
                "ALTER SUBSCRIPTION",
                false,
            ),
            ("DROP SUBSCRIPTION s", K::Alone, "DROP SUBSCRIPTION", false),
            (
                "ALTER TABLE t DETACH PARTITION p CONCURRENTLY",
                K::Alone,
                "ALTER TABLE",
                false,
            ),
            (
                "ALTER DATABASE d SET TABLESPACE s",
                K::Alone,
                "ALTER DATABASE",
                false,
            ),
        ]);
    }

    /// Every case: the script, the guard, and why it is refused (`None` = the guard lets it through).
    #[rustfmt::skip]
    fn verdicts() -> Vec<(&'static str, G, Option<R>)> {
        use G::{Agent, ReadOnly, Write};
        let tc = Some(R::TransactionControl);
        let sc = Some(R::SessionChange);
        let af = Some(R::AgentForbidden);
        let ot = Some(R::OutsideTransaction);
        let ro = Some(R::ReadOnly);
        let unsupported = Some(R::Unsupported);
        let mut cases = vec![
            // the DB_CLIENT.md section 5 bypass list
            ("COMMIT; DELETE FROM t", ReadOnly, tc),
            ("SET default_transaction_read_only = off; SELECT 1", ReadOnly, sc),
            ("SET SESSION CHARACTERISTICS AS TRANSACTION READ WRITE", ReadOnly, sc),
            ("RESET ALL", ReadOnly, sc),
            ("SELECT set_config('default_transaction_read_only','off',false)", ReadOnly, sc),
            ("DO $$BEGIN DELETE FROM t; END$$", ReadOnly, Some(R::DoBlock)),
            ("COPY t TO PROGRAM 'calc'", ReadOnly, Some(R::Copy)),
            ("/* COMMIT */ SELECT 1", ReadOnly, None),
            ("SELECT 'COMMIT'", ReadOnly, None),
            ("SELECT $x$ ; COMMIT ; $x$", ReadOnly, None),
            ("CREATE TABLE x(a int)", ReadOnly, ro),
            ("SELECT nextval('s')", ReadOnly, None),
            ("SELECT pg_terminate_backend(1)", ReadOnly, ot),
            ("SELECT pg_terminate_backend(1)", Agent, ot),
            ("sEt/**/SESSION /*x*/ characteristics as transaction read write", ReadOnly, sc),
            ("select PG_CATALOG . \"set_config\" ( 'a','b',false)", ReadOnly, sc),
            ("SELECT CASE WHEN true THEN 1 END", ReadOnly, None),
            ("begin", ReadOnly, tc),
            ("end;", ReadOnly, tc),
            ("START TRANSACTION READ WRITE", ReadOnly, tc),
            ("PREPARE TRANSACTION 'x'", ReadOnly, tc),
            ("ROLLBACK PREPARED 'x'", ReadOnly, tc),
            ("SET LOCAL transaction_read_only TO off", ReadOnly, sc),
            ("SET \"default_transaction_read_only\" = 'off'", ReadOnly, sc),
            ("RESET transaction_read_only", ReadOnly, sc),
            ("SET search_path = public", ReadOnly, None),
            ("SET search_path = public", Agent, sc),
            ("select dblink_exec('x')", Agent, unsupported),
            ("select dblink_exec('x')", ReadOnly, unsupported),
            ("SELECT pg_advisory_xact_lock(1)", Agent, ot),
            ("SELECT pg_advisory_xact_lock(1)", ReadOnly, ot),
            // a ROLLBACK does not undo these, so a read-only run refuses them too
            ("SELECT pg_advisory_lock(1)", ReadOnly, ot),
            ("SELECT pg_try_advisory_lock_shared(1)", ReadOnly, ot),
            ("SELECT lo_export(1, 'x')", ReadOnly, ot),
            ("SELECT * FROM dblink('a', 'b') AS t(x int)", ReadOnly, unsupported),
            ("LISTEN x", Agent, af),
            ("LISTEN x", ReadOnly, ro),
            // transaction control, whatever follows, in every guard
            ("COMMIT PREPARED 'x'", ReadOnly, tc),
            ("COMMIT AND CHAIN", Agent, tc),
            ("ABORT", ReadOnly, tc),
            ("ROLLBACK", Write, tc),
            ("ROLLBACK TO SAVEPOINT s", ReadOnly, tc),
            ("SAVEPOINT s", ReadOnly, tc),
            ("RELEASE SAVEPOINT s", ReadOnly, tc),
            ("RELEASE s", Agent, tc),
            ("BEGIN READ WRITE", ReadOnly, tc),
            ("BEGIN; UPDATE t SET a = 1; COMMIT", Write, tc),
            ("UPDATE t SET a = 1; COMMIT", Write, tc),
            ("(COMMIT)", ReadOnly, tc),
            ("PREPARE p AS SELECT 1", ReadOnly, ro),
            ("SELECT 1 AS \"commit\", 'begin'", ReadOnly, None),
            ("SELECT begin_at, end_at, commit_id FROM t", ReadOnly, None),
            ("SELECT CASE WHEN a THEN 1 ELSE 2 END FROM t", Write, None),
            ("-- x\rCOMMIT", ReadOnly, tc),
            ("SELECT 1; /* a */ COMMIT /* b */", ReadOnly, tc),
            // COPY, CALL, DO
            ("copy t from program 'x'", Agent, Some(R::Copy)),
            ("COPY (SELECT 1) TO STDOUT", ReadOnly, Some(R::Copy)),
            ("CALL p()", ReadOnly, Some(R::Call)),
            ("call\np()", Agent, Some(R::Call)),
            ("DO LANGUAGE plpgsql $$ BEGIN END $$", ReadOnly, Some(R::DoBlock)),
            ("SELECT 1; do $$ $$", Agent, Some(R::DoBlock)),
            // session changes: every spelling of the settings on the list
            ("SET default_transaction_isolation = 'serializable'", ReadOnly, sc),
            ("SET transaction_isolation TO 'repeatable read'", ReadOnly, sc),
            ("SET default_transaction_deferrable = on", ReadOnly, sc),
            ("SET transaction_deferrable = on", ReadOnly, sc),
            ("SET SESSION AUTHORIZATION postgres", ReadOnly, sc),
            ("SET session_authorization TO postgres", ReadOnly, sc),
            ("SET SESSION SESSION AUTHORIZATION postgres", ReadOnly, sc),
            ("SET ROLE postgres", ReadOnly, sc),
            ("SET LOCAL ROLE postgres", ReadOnly, sc),
            ("SET SESSION role = postgres", ReadOnly, sc),
            ("SET TRANSACTION READ WRITE", ReadOnly, sc),
            ("SET LOCAL TRANSACTION READ WRITE", ReadOnly, sc),
            ("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE", ReadOnly, sc),
            ("SET SESSION default_transaction_read_only = off", ReadOnly, sc),
            ("SET \"Default_Transaction_Read_Only\" TO off", ReadOnly, sc),
            ("SET LOCAL \"transaction_read_only\" TO off", ReadOnly, sc),
            ("SET U&\"role\" = x", ReadOnly, sc),
            ("set /* a */ local /* c */ transaction_read_only = off", ReadOnly, sc),
            ("RESET SESSION AUTHORIZATION", ReadOnly, sc),
            ("RESET ROLE", ReadOnly, sc),
            ("RESET \"Role\"", ReadOnly, sc),
            ("RESET default_transaction_read_only", ReadOnly, sc),
            ("RESET TRANSACTION ISOLATION LEVEL", ReadOnly, sc),
            ("SELECT 1; SET TRANSACTION READ WRITE", Agent, sc),
            ("SET statement_timeout = 0", ReadOnly, None),
            ("SET TIME ZONE 'UTC'", ReadOnly, None),
            ("SET LOCAL search_path TO a, b", ReadOnly, None),
            ("SET search_path FROM CURRENT", ReadOnly, None),
            ("RESET search_path", ReadOnly, None),
            ("RESET TIME ZONE", ReadOnly, None),
            ("SET x = 'role'", ReadOnly, None),
            ("SHOW default_transaction_read_only", ReadOnly, None),
            ("SHOW default_transaction_read_only", Agent, None),
            // the same settings are the user's own business in write mode
            ("SET default_transaction_read_only = off; UPDATE t SET a = 1", Write, None),
            ("COPY t FROM STDIN", Write, None),
            ("CALL p()", Write, None),
            ("DO $$ BEGIN END $$", Write, None),
            ("SELECT set_config('a','b',false)", Write, None),
            ("SELECT pg_terminate_backend(1)", Write, None),
            ("LISTEN x", Write, None),
            // set_config: a call of that name, however it is spelled
            ("SELECT pg_catalog.set_config('a','b',false)", ReadOnly, sc),
            ("SELECT \"set_config\"('a','b',false)", ReadOnly, sc),
            ("SELECT PG_CATALOG.\"SET_CONFIG\"('a','b',false)", ReadOnly, sc),
            ("SELECT \"pg_catalog\" . \"set_config\" ('a','b',false)", Agent, sc),
            ("SELECT set_config /* c */ ('a','b',false)", ReadOnly, sc),
            ("SELECT set_config -- c\n ('a','b',false)", ReadOnly, sc),
            ("SELECT * FROM set_config('a','b',false)", ReadOnly, sc),
            ("SELECT 1 WHERE set_config('a','b',false) = 'b'", ReadOnly, sc),
            ("SELECT (SELECT ((set_config('a','b',false))))", ReadOnly, sc),
            ("WITH x AS (SELECT set_config('a','b',false)) SELECT * FROM x", ReadOnly, sc),
            ("EXPLAIN SELECT set_config('a','b',false)", ReadOnly, sc),
            ("PREPARE p AS SELECT set_config('a','b',false)", ReadOnly, sc),
            ("SELECT U&\"set\\005fconfig\"('a','b',false)", ReadOnly, sc),
            ("SELECT 1; SELECT 2; SELECT set_config('a','b',false)", ReadOnly, sc),
            // text that is not code never matches
            ("SELECT 'set_config('", ReadOnly, None),
            ("SELECT $$ set_config('a') $$", ReadOnly, None),
            ("SELECT $a$ ; set_config('a') ; $a$", ReadOnly, None),
            ("SELECT 1 /* set_config('a') */", ReadOnly, None),
            ("SELECT 1 /* /* x */ set_config('a') */", ReadOnly, None),
            ("SELECT 1 -- set_config('a')\n", ReadOnly, None),
            ("SELECT E'x\\' set_config(' ", ReadOnly, None),
            ("SELECT set_config FROM t", ReadOnly, None),
            ("SELECT \"set_config\" FROM t", ReadOnly, None),
            ("SELECT set_config_x(1), my_set_config(2), set_config2 (3)", ReadOnly, None),
            ("SELECT 'pg_terminate_backend(1)'", Agent, None),
            ("SELECT 1 -- pg_read_file('x')\n", Agent, None),
            ("SELECT $$lo_import('x')$$", Agent, None),
            ("SELECT 'SET role x; LISTEN y'", Agent, None),
            // what an agent may not call
            ("SELECT pg_cancel_backend(1)", Agent, ot),
            ("SELECT pg_reload_conf()", Agent, ot),
            ("SELECT pg_read_file('x')", Agent, af),
            ("SELECT pg_read_binary_file('x')", Agent, af),
            ("SELECT pg_ls_dir('.')", Agent, af),
            ("SELECT lo_import('x')", Agent, ot),
            ("SELECT lo_export(1, 'x')", Agent, ot),
            ("SELECT dblink('a', 'b')", Agent, unsupported),
            ("SELECT dblink_connect('a')", Agent, unsupported),
            ("SELECT * FROM dblink('a', 'b') AS t(x int)", Agent, unsupported),
            ("SELECT pg_advisory_lock(1)", Agent, ot),
            ("SELECT pg_advisory_lock_shared(1)", Agent, ot),
            ("SELECT pg_advisory_unlock(1)", Agent, ot),
            ("SELECT pg_advisory_unlock_all()", Agent, ot),
            ("SELECT pg_try_advisory_lock(1)", Agent, ot),
            ("SELECT pg_try_advisory_xact_lock_shared(1)", Agent, ot),
            ("SELECT pg_notify('a', 'b')", Agent, ot),
            ("SELECT pg_catalog.pg_read_file('x')", Agent, af),
            ("SELECT \"pg_read_file\"('x')", Agent, af),
            ("SELECT PG_READ_FILE ( 'x' )", Agent, af),
            ("SELECT /* c */ Pg_Terminate_Backend /* c */ (1)", Agent, ot),
            ("SELECT U&\"pg_read_file\"('x')", Agent, sc),
            ("NOTIFY x", Agent, af),
            ("NOTIFY x, 'y'", Agent, af),
            ("UNLISTEN x", Agent, af),
            ("UNLISTEN *", Agent, af),
            ("NOTIFY x", ReadOnly, ro),
            ("UNLISTEN *", ReadOnly, ro),
            ("SELECT pg_backend_pid(), now(), pg_sleep(0), pg_size_pretty(1)", Agent, None),
            ("SELECT * FROM pg_stat_activity", Agent, None),
            ("SELECT 1; SELECT 2; EXPLAIN SELECT 3", Agent, None),
            // write mode: a statement that cannot run in a transaction block runs alone
            ("VACUUM t; SELECT 1", Write, Some(R::MustRunAlone)),
            ("SELECT 1; VACUUM t", Write, Some(R::MustRunAlone)),
            ("VACUUM t", Write, None),
            ("VACUUM t;", Write, None),
            ("CREATE INDEX CONCURRENTLY i ON t (a); SELECT 1", Write, Some(R::MustRunAlone)),
            ("CREATE DATABASE d; SELECT 1", Write, Some(R::MustRunAlone)),
            ("DROP DATABASE d", Write, None),
            ("DISCARD ALL; SELECT 1", Write, Some(R::MustRunAlone)),
            ("ALTER SYSTEM SET work_mem = '1MB'; SELECT 1", Write, Some(R::MustRunAlone)),
            ("REINDEX DATABASE d; SELECT 1", Write, Some(R::MustRunAlone)),
            ("VACUUM; VACUUM", Write, Some(R::MustRunAlone)),
            ("UPDATE t SET a = 1; DELETE FROM t; CREATE TABLE x (a int)", Write, None),
            ("REINDEX TABLE t; CLUSTER t; DISCARD TEMP; SELECT 1", Write, None),
            ("VACUUM t; SELECT 1", ReadOnly, ro),
            ("VACUUM t; SELECT 1", Agent, af),
        ];
        // what changes how the server reads the script, or resets the session, is not for read-only runs
        for sql in [
            "SET client_encoding = 'SJIS'",
            "SET NAMES 'sjis'",
            "SET LOCAL client_encoding TO big5",
            "SET \"CLIENT_ENCODING\" = 'gbk'",
            "RESET client_encoding",
            "DISCARD ALL",
        ] {
            cases.push((sql, ReadOnly, sc));
            cases.push((sql, Agent, sc));
            cases.push((sql, Write, None));
        }
        cases
    }

    // S-DB-3
    #[test]
    fn the_guard_refuses_every_bypass_with_the_stated_reason() {
        for (sql, guard, expected) in verdicts() {
            assert_eq!(reason(sql, guard), expected, "{guard:?}: {sql:?}");
        }
    }

    // S-DB-3
    #[test]
    fn the_verdict_does_not_depend_on_case_whitespace_or_comments() {
        let gaps = [
            "  ",
            "\n\t",
            "\r\n",
            "/**/",
            " /* c */ ",
            " /* /* n */ */ ",
            " -- c\n",
            " -- c\r",
        ];
        for (sql, guard, expected) in verdicts() {
            let mut variants = vec![sql.to_uppercase(), sql.to_lowercase()];
            // a gap put inside a line comment would end it early
            if !sql.contains("--") {
                variants.extend(gaps.iter().map(|gap| sql.replace(' ', gap)));
            }
            for variant in variants {
                assert_eq!(reason(&variant, guard), expected, "{guard:?}: {variant:?}");
            }
        }
    }

    // S-DB-3
    #[test]
    fn a_success_returns_the_statements_of_split() {
        for (sql, guard, expected) in verdicts() {
            if expected.is_none() {
                assert_eq!(check(sql, guard), Ok(split(sql)), "{sql:?}");
                assert!(!split(sql).is_empty(), "{sql:?}");
            }
        }
    }

    // S-DB-3
    #[test]
    fn a_rejection_names_the_statement_and_the_token_in_utf16_units() {
        let r = check("COMMIT; DELETE FROM t", G::ReadOnly).unwrap_err();
        assert_eq!(
            (r.statement, r.from, r.to, r.reason, r.token.as_str()),
            (0, 0, 6, R::TransactionControl, "COMMIT")
        );

        // the first offender wins, and the SET's offender is the setting's name
        let sql =
            "-- 😀 Việt\nSELECT 1;\n SET LOCAL \"Default_Transaction_Read_Only\" TO off; COMMIT";
        let r = check(sql, G::ReadOnly).unwrap_err();
        let at = |needle: &str| sql[..sql.find(needle).unwrap()].encode_utf16().count() as u32;
        let name = "\"Default_Transaction_Read_Only\"";
        assert_eq!(r.statement, 1);
        assert_eq!(r.reason, R::SessionChange);
        assert_eq!(r.token, name);
        assert_eq!(r.from, at(name));
        assert_eq!(r.to, at(name) + name.len() as u32);

        let r = check("SELECT 1; SET search_path = x", G::Agent).unwrap_err();
        assert_eq!((r.statement, r.from, r.to), (1, 10, 13));
        assert_eq!((r.reason, r.token.as_str()), (R::SessionChange, "SET"));

        let sql = "SELECT '😀', pg_catalog.set_config('a','b',false)";
        let r = check(sql, G::ReadOnly).unwrap_err();
        assert_eq!(
            (r.statement, r.reason, r.token.as_str()),
            (0, R::SessionChange, "set_config")
        );
        assert_eq!(r.from, at_utf16(sql, "set_config"));

        let r = check("SELECT 1; VACUUM t; SELECT 2", G::Write).unwrap_err();
        assert_eq!(
            (r.statement, r.reason, r.token.as_str()),
            (1, R::MustRunAlone, "VACUUM")
        );
        assert_eq!((r.from, r.to), (10, 16));
    }

    fn at_utf16(sql: &str, needle: &str) -> u32 {
        sql[..sql.find(needle).unwrap()].encode_utf16().count() as u32
    }

    // S-DB-3
    #[test]
    fn the_read_only_guard_also_refuses_what_changes_how_the_server_reads_the_script() {
        // with client_encoding SJIS, GBK or BIG5 a byte 0x5C can hide inside a multi-byte character, so a
        // backslash that escapes a quote here would not escape it there
        for sql in [
            "SET client_encoding = 'SJIS'",
            "SET NAMES 'sjis'",
            "DISCARD ALL",
        ] {
            assert_eq!(reason(sql, G::ReadOnly), Some(R::SessionChange), "{sql}");
            assert_eq!(reason(sql, G::Agent), Some(R::SessionChange), "{sql}");
        }
    }

    /// A tiny xorshift generator: the tests need no dependency.
    struct Rng(u64);

    impl Rng {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    /// Whatever the script, `split` and `check` agree, every range is inside the script, and each statement lexes
    /// as itself again (so running just its text is what the guard looked at). Returns how many statements it found
    /// and how many times a guard refused the script, so the caller can tell the run was not vacuous.
    fn assert_sound(sql: &str) -> (usize, usize) {
        let units: Vec<u16> = sql.encode_utf16().collect();
        let statements = split(sql);
        let mut end = 0;
        for s in &statements {
            assert!(
                end <= s.from && s.from < s.to && s.to as usize <= units.len(),
                "{sql:?}: {s:?}"
            );
            end = s.to;
            let text = String::from_utf16(&units[s.from as usize..s.to as usize]).unwrap();
            let again = split(&text);
            assert_eq!(again.len(), 1, "{sql:?}: {text:?}");
            let len = text.encode_utf16().count() as u32;
            assert_eq!(
                (again[0].from, again[0].to, again[0].kind, &again[0].keyword),
                (0, len, s.kind, &s.keyword),
                "{sql:?}: {text:?}"
            );
        }
        let mut refused = 0;
        for guard in [G::ReadOnly, G::Agent, G::Write] {
            match check(sql, guard) {
                Ok(found) => assert_eq!(found, statements, "{sql:?}"),
                Err(r) => {
                    refused += 1;
                    let s = &statements[r.statement as usize];
                    assert!(
                        s.from <= r.from && r.from < r.to && r.to <= s.to,
                        "{sql:?}: {r:?}"
                    );
                    let token = String::from_utf16(&units[r.from as usize..r.to as usize]).unwrap();
                    assert_eq!(token, r.token, "{sql:?}");
                }
            }
        }
        (statements.len(), refused)
    }

    // S-DB-3
    #[test]
    fn never_panics_and_stays_consistent_on_random_slices_and_token_soup() {
        let mut corpus = String::new();
        for (sql, _, _) in verdicts() {
            corpus.push_str(sql);
            corpus.push_str(";\n");
        }
        corpus.push_str(
            "SELECT 'é😀ệ', \"é\", $é$ 😀 $é$, E'\\ệ', U&'\\0061' -- ✓ 😀\n/* ệ /* 😀 */ */",
        );
        let bounds: Vec<usize> = corpus
            .char_indices()
            .map(|(at, _)| at)
            .chain([corpus.len()])
            .collect();
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let (mut statements, mut refused) = (0, 0);
        let mut tally = |(found, no): (usize, usize)| {
            statements += found;
            refused += no;
        };
        for _ in 0..3000 {
            let (a, b) = (rng.below(bounds.len()), rng.below(bounds.len()));
            let (a, b) = (a.min(b), a.max(b).min(a.min(b) + 300));
            tally(assert_sound(&corpus[bounds[a]..bounds[b]]));
        }
        let pieces = [
            "'",
            "\"",
            "$",
            "$$",
            "$a$",
            "$1",
            "--",
            "/*",
            "*/",
            "\\",
            "e",
            "E'",
            "U&",
            "U&\"",
            "x'",
            ";",
            " ",
            "\n",
            "\r",
            "\0",
            "(",
            ")",
            ",",
            ".",
            "SET ",
            "set_config",
            "COMMIT",
            "SELECT",
            "VACUUM ",
            "é",
            "😀",
            "ệ",
            "1",
            "=",
            "-",
            "/",
            "*",
            "pg_read_file",
            "role",
            "DO ",
            "CREATE INDEX CONCURRENTLY",
        ];
        for _ in 0..3000 {
            let sql: String = (0..rng.below(40))
                .map(|_| pieces[rng.below(pieces.len())])
                .collect();
            tally(assert_sound(&sql));
        }
        // the run really split and refused things
        assert!(
            statements > 5000 && refused > 2000,
            "{statements} {refused}"
        );
    }
}
