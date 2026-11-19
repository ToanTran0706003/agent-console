use std::sync::Arc;

use rusqlite::params;

use crate::db::Db;
use crate::model::{Host, HostKind};
use crate::{proc, CoreError, Result};

/// WSL output is UTF-16LE (a Unix `wsl` and test fixtures may print UTF-8).
/// Drop the leading BOM and NULs, preserving line boundaries for each parser.
pub(crate) fn decode_wsl_output(bytes: &[u8]) -> String {
    let text = if looks_like_utf16le(bytes) {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .replace('\0', "")
}

/// Docker Desktop's own two distros, `docker-desktop` and `docker-desktop-data`, are not places to run sessions:
/// hidden, whatever their case (S-VM-2, M11 plan "Edge cases"). Exactly those two names: a distro that only starts
/// with one of them (or contains it) is an ordinary distro.
pub(crate) fn is_hidden_distro(name: &str) -> bool {
    ["docker-desktop", "docker-desktop-data"]
        .iter()
        .any(|hidden| name.eq_ignore_ascii_case(hidden))
}

/// Parses the output of `wsl.exe -l -q`: distro names, with CRs and blank lines
/// removed, duplicate names kept once and Docker Desktop's distros left out.
pub fn parse_wsl_list(bytes: &[u8]) -> Vec<String> {
    let text = decode_wsl_output(bytes);
    let mut names: Vec<String> = Vec::new();
    for line in text
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty() && !is_hidden_distro(l))
    {
        if !names.iter().any(|n| n == line) {
            names.push(line.to_string());
        }
    }
    names
}

/// An even number of bytes that starts with the UTF-16LE BOM, or whose second byte of each of the
/// first four pairs is 0 (ASCII text in UTF-16LE, which is what `wsl.exe` prints: no BOM).
fn looks_like_utf16le(bytes: &[u8]) -> bool {
    bytes.len().is_multiple_of(2)
        && !bytes.is_empty()
        && (bytes.starts_with(&[0xFF, 0xFE])
            || bytes.iter().take(8).skip(1).step_by(2).all(|&b| b == 0))
}

/// The machines sessions run on. `local` always exists; WSL distros are added by [`HostService::detect`]
/// and start disabled (v1 does not run sessions on them).
pub struct HostService {
    db: Arc<Db>,
}

impl HostService {
    pub fn new(db: Arc<Db>) -> HostService {
        HostService { db }
    }

    /// Makes sure the `local` row exists and carries this computer's current name (`COMPUTERNAME`).
    pub fn ensure_local(&self) -> Result<()> {
        let name = std::env::var("COMPUTERNAME")
            .ok()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "localhost".to_string());
        self.db.conn().execute(
            "INSERT INTO hosts(id, kind, name, distro, enabled) VALUES ('local', 'local', ?1, NULL, 1) \
             ON CONFLICT(id) DO UPDATE SET kind = 'local', name = excluded.name, enabled = 1",
            [name],
        )?;
        Ok(())
    }

    /// This computer first, then the others by name. Rows of Docker Desktop's distros that an earlier version of the
    /// app stored stay in the database but are not listed.
    pub fn list(&self) -> Result<Vec<Host>> {
        let conn = self.db.conn();
        let mut stmt = conn.prepare(
            "SELECT id, kind, name, distro, enabled FROM hosts \
             ORDER BY kind != 'local', name COLLATE NOCASE, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, bool>(4)?,
            ))
        })?;
        let mut hosts = Vec::new();
        for row in rows {
            let (id, kind, name, distro, enabled) = row?;
            let kind = match kind.as_str() {
                "local" => HostKind::Local,
                "wsl" => HostKind::Wsl,
                other => return Err(CoreError::Invalid(format!("unknown host kind {other:?}"))),
            };
            if kind == HostKind::Wsl && distro.as_deref().is_some_and(is_hidden_distro) {
                continue;
            }
            hosts.push(Host {
                id,
                kind,
                name,
                distro,
                enabled,
            });
        }
        Ok(hosts)
    }

    /// Asks `wsl.exe -l -q` which distros exist and adds the unseen ones as disabled hosts. A missing
    /// or failing `wsl.exe` means "no distros", never an error.
    pub fn detect(&self) -> Result<Vec<Host>> {
        let output = proc::cmd("wsl.exe")
            .args(["-l", "-q"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| o.stdout);
        self.detect_with(output)
    }

    /// [`HostService::detect`] on output already in hand (`None`: `wsl.exe` was not available).
    pub fn detect_with(&self, output: Option<Vec<u8>>) -> Result<Vec<Host>> {
        let distros = output.map(|b| parse_wsl_list(&b)).unwrap_or_default();
        {
            let conn = self.db.conn();
            for distro in distros {
                conn.execute(
                    "INSERT OR IGNORE INTO hosts(id, kind, name, distro, enabled) VALUES (?1, 'wsl', ?2, ?2, 0)",
                    params![format!("wsl:{distro}"), distro],
                )?;
            }
        }
        self.list()
    }
}
