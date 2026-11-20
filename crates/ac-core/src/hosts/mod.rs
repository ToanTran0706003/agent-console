use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::params;

use crate::db::Db;
use crate::model::{Host, HostKind, HostPatch};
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

/// RED STUB (M11-T14): `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$` for an SSH alias or a container name.
pub fn valid_target(_s: &str) -> bool {
    false
}

/// RED STUB (M11-T14): an absolute POSIX path for a host's work folder.
fn valid_work_root(_s: &str) -> bool {
    false
}

/// RED STUB (M11-T14): the `Host` aliases of an OpenSSH config text.
pub fn parse_ssh_config(_text: &str) -> Vec<String> {
    Vec::new()
}

/// RED STUB (M11-T14): `<home>/.ssh/config`.
fn ssh_config_path(home: &Path) -> PathBuf {
    home.join("config")
}

/// RED STUB (M11-T14): the aliases of one config file; no file or no access is an empty list.
fn read_ssh_aliases(_path: &Path) -> Vec<String> {
    Vec::new()
}

/// RED STUB (M11-T14): the aliases of `~/.ssh/config`.
pub fn ssh_aliases() -> Vec<String> {
    Vec::new()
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
                target: None,
                work_root: None,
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

    /// RED STUB (M11-T14): adds an SSH host by its alias.
    pub fn add_ssh(&self, _alias: &str) -> Result<Host> {
        Err(CoreError::Invalid("not implemented".into()))
    }

    /// RED STUB (M11-T14): adds a Docker container as a host.
    pub fn add_docker(&self, _container: &str) -> Result<Host> {
        Err(CoreError::Invalid("not implemented".into()))
    }

    /// RED STUB (M11-T14): enables or disables a host, sets or clears its work folder.
    pub fn update(&self, _id: &str, _patch: HostPatch) -> Result<Host> {
        Err(CoreError::Invalid("not implemented".into()))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::temp_dir;

    fn service() -> HostService {
        let svc = HostService::new(Arc::new(Db::open_in_memory().unwrap()));
        svc.ensure_local().unwrap();
        svc
    }

    fn host(svc: &HostService, id: &str) -> Host {
        svc.list()
            .unwrap()
            .into_iter()
            .find(|h| h.id == id)
            .unwrap_or_else(|| panic!("no host {id}"))
    }

    fn utf16le(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    // The hand-written form of `^[A-Za-z0-9][A-Za-z0-9._@-]{0,63}$`: an alias that starts with `-` would become an ssh
    // option (`-oProxyCommand=...`), and the rest is what no shell, argument list or file name should ever see.
    #[test]
    fn target_rejects_dash_space_meta() {
        let rejected = [
            "-oProxyCommand=x",
            "-",
            "-a",
            "--",
            "a b",
            " a",
            "a ",
            "a\tb",
            "a;b",
            "a|b",
            "a&b",
            "a&&b",
            "a$b",
            "$(id)",
            "a`b`",
            "a'b",
            "a\"b",
            "a\nb",
            "a\n",
            "\na",
            "a\rb",
            "a\0b",
            "\0",
            "a/b",
            "/a",
            "a\\b",
            "a*",
            "a?",
            "a!",
            "a#",
            "a%",
            "a(b)",
            "a<b",
            "a>b",
            ".a",
            "_a",
            "@a",
            "",
            "\u{e9}",
            "caf\u{e9}",
            "ubuntu-\u{1ee9}",
            "a\u{a0}b",
            "\u{ff55}buntu",
        ];
        for bad in rejected {
            assert!(!valid_target(bad), "{bad:?} must be rejected");
        }
        assert!(
            !valid_target(&"a".repeat(65)),
            "65 characters is one too many"
        );
        let accepted = [
            "ubuntu",
            "Ubuntu-22.04",
            "my-box.lan",
            "user@host",
            "a",
            "Z",
            "0",
            "9lives",
            "a_b",
            "a.b-c_d@e",
        ];
        for ok in accepted {
            assert!(valid_target(ok), "{ok:?} must be accepted");
        }
        assert!(valid_target(&"a".repeat(64)), "64 characters is the limit");
    }

    // S-VM-8
    #[test]
    fn add_rejects_bad_targets_and_never_echoes_them() {
        let svc = service();
        for bad in [
            "-oProxyCommand=x",
            "a b",
            "a;b",
            "a\nb",
            "a\0b",
            "a/b",
            "",
            "caf\u{e9}",
            &"a".repeat(65),
        ] {
            for err in [
                svc.add_ssh(bad).unwrap_err(),
                svc.add_docker(bad).unwrap_err(),
            ] {
                let CoreError::Invalid(text) = &err else {
                    panic!("{bad:?}: expected Invalid, got {err:?}");
                };
                assert!(
                    !text.chars().any(char::is_control),
                    "{bad:?}: the error repeats a control character: {text:?}"
                );
                assert!(
                    bad.is_empty() || !text.contains(bad),
                    "{bad:?}: the error repeats the input"
                );
                assert!(!text.contains("not implemented"), "{bad:?}: {text}");
            }
        }
        let ids: Vec<_> = svc.list().unwrap().into_iter().map(|h| h.id).collect();
        assert_eq!(ids, ["local"], "a refused add leaves no row");
    }

    // S-VM-8
    #[test]
    fn add_ssh_and_docker_create_enabled_hosts() {
        let svc = service();
        let ssh = svc.add_ssh("build-box").unwrap();
        assert_eq!(
            ssh,
            Host {
                id: "ssh:build-box".into(),
                kind: HostKind::Ssh,
                name: "build-box".into(),
                distro: None,
                enabled: true,
                target: Some("build-box".into()),
                work_root: None,
            }
        );
        let docker = svc.add_docker("web.1").unwrap();
        assert_eq!(docker.id, "docker:web.1");
        assert_eq!(docker.kind, HostKind::Docker);
        assert_eq!(docker.name, "web.1");
        assert_eq!(docker.target.as_deref(), Some("web.1"));
        assert!(docker.enabled);
        assert_eq!(docker.distro, None);
        assert_eq!(docker.work_root, None);
        assert_eq!(serde_json::to_value(docker.kind).unwrap(), "docker");

        // this computer first, then by name; what was returned is what was stored
        let listed = svc.list().unwrap();
        let ids: Vec<_> = listed.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["local", "ssh:build-box", "docker:web.1"]);
        assert_eq!(listed[1], ssh);
        assert_eq!(listed[2], docker);

        // the same alias again is refused and changes nothing; an alias and a container of one name are two hosts
        svc.update(
            "ssh:build-box",
            HostPatch {
                enabled: Some(false),
                work_root: None,
            },
        )
        .unwrap();
        assert!(matches!(
            svc.add_ssh("build-box"),
            Err(CoreError::Conflict(_))
        ));
        assert!(!host(&svc, "ssh:build-box").enabled, "not re-enabled");
        assert!(matches!(
            svc.add_docker("web.1"),
            Err(CoreError::Conflict(_))
        ));
        svc.add_docker("build-box").unwrap();
        assert_eq!(svc.list().unwrap().len(), 4);
    }

    // S-VM-8
    #[test]
    fn host_update_sets_enabled_and_work_folder() {
        let svc = service();
        svc.add_ssh("box").unwrap();
        let none = HostPatch::default();
        assert_eq!(
            svc.update("ssh:box", none).unwrap(),
            host(&svc, "ssh:box"),
            "an empty patch changes nothing"
        );

        let off = HostPatch {
            enabled: Some(false),
            work_root: None,
        };
        let h = svc.update("ssh:box", off).unwrap();
        assert!(!h.enabled);
        assert_eq!(h.work_root, None);

        let folder = HostPatch {
            enabled: None,
            work_root: Some(Some("/home/dev/work".into())),
        };
        let h = svc.update("ssh:box", folder).unwrap();
        assert!(!h.enabled, "a key that is absent leaves the field alone");
        assert_eq!(h.work_root.as_deref(), Some("/home/dev/work"));
        assert_eq!(host(&svc, "ssh:box"), h, "stored, not only returned");

        let clear = HostPatch {
            enabled: Some(true),
            work_root: Some(None),
        };
        let h = svc.update("ssh:box", clear).unwrap();
        assert!(h.enabled);
        assert_eq!(h.work_root, None);

        // a WSL distro has a work folder too, and keeps its distro
        svc.detect_with(Some(utf16le("Ubuntu\r\n"))).unwrap();
        let folder = HostPatch {
            enabled: Some(true),
            work_root: Some(Some("/home/dev/ac".into())),
        };
        let h = svc.update("wsl:Ubuntu", folder).unwrap();
        assert!(h.enabled);
        assert_eq!(h.distro.as_deref(), Some("Ubuntu"));
        assert_eq!(h.work_root.as_deref(), Some("/home/dev/ac"));
        assert_eq!(h.kind, HostKind::Wsl);
    }

    // S-VM-8
    #[test]
    fn host_update_rejects_bad_work_folders_and_changes_nothing() {
        let svc = service();
        svc.add_docker("ctr").unwrap();
        let keep = HostPatch {
            enabled: None,
            work_root: Some(Some("/srv/ok".into())),
        };
        svc.update("docker:ctr", keep).unwrap();
        let too_long = format!("/{}", "a".repeat(4096));
        let bad_folders = [
            "",
            "work",
            "./work",
            "~",
            "~/work",
            "C:\\work",
            "\\srv\\work",
            "/",
            "//",
            "/./",
            "/.",
            "/a/../b",
            "/..",
            "/a/..",
            "/a/../",
            "/a\0b",
            "/a\nb",
            "/a\rb",
            "/a\tb",
            "/a\u{7f}b",
            &too_long,
        ];
        for bad in bad_folders {
            let patch = HostPatch {
                enabled: Some(false),
                work_root: Some(Some(bad.to_string())),
            };
            let err = svc.update("docker:ctr", patch).unwrap_err();
            let CoreError::Invalid(text) = &err else {
                panic!("{bad:?}: expected Invalid, got {err:?}");
            };
            assert!(
                !text.chars().any(char::is_control) && !text.contains("not implemented"),
                "{bad:?}: {text:?}"
            );
            let h = host(&svc, "docker:ctr");
            assert!(h.enabled, "{bad:?}: all of the patch or none of it");
            assert_eq!(h.work_root.as_deref(), Some("/srv/ok"), "{bad:?}");
        }
        let longest = format!("/{}", "a".repeat(4095));
        for ok in [
            "/home/dev/work",
            "/home/dev/work/",
            "/srv/with space",
            "/a/..b",
            "/a/b..",
            "/a/.hidden",
            "/a//b",
            longest.as_str(),
        ] {
            let patch = HostPatch {
                enabled: None,
                work_root: Some(Some(ok.to_string())),
            };
            let h = svc.update("docker:ctr", patch).unwrap();
            assert_eq!(h.work_root.as_deref(), Some(ok));
        }
    }

    // S-VM-8
    #[test]
    fn host_update_knows_its_hosts() {
        let svc = service();
        let folder = HostPatch {
            enabled: None,
            work_root: Some(Some("/home/x".into())),
        };
        let err = svc.update("local", folder).unwrap_err();
        assert!(matches!(err, CoreError::Invalid(_)), "{err:?}");
        assert_eq!(host(&svc, "local").work_root, None);
        let clear = HostPatch {
            enabled: None,
            work_root: Some(None),
        };
        svc.update("local", clear.clone()).unwrap();

        let err = svc.update("ssh:nope", clear).unwrap_err();
        assert!(matches!(err, CoreError::NotFound(_)), "{err:?}");
    }

    // The patch crosses IPC as JSON: only an explicit `null` clears the folder.
    #[test]
    fn host_patch_json_null_clears_the_folder() {
        let p: HostPatch = serde_json::from_str("{}").unwrap();
        assert_eq!(p, HostPatch::default());
        let p: HostPatch = serde_json::from_str(r#"{"work_root":null}"#).unwrap();
        assert_eq!(p.work_root, Some(None));
        assert_eq!(p.enabled, None);
        let p: HostPatch =
            serde_json::from_str(r#"{"enabled":false,"work_root":"/srv/w"}"#).unwrap();
        assert_eq!(
            p,
            HostPatch {
                enabled: Some(false),
                work_root: Some(Some("/srv/w".into())),
            }
        );
    }

    const SSH_CONFIG: [&str; 28] = [
        "\u{feff}Host build-box",
        "# my machines",
        "    HostName 10.0.0.5",
        "    User root",
        "    IdentityFile ~/.ssh/id_ed25519",
        "HOST staging prod.example.com # the second one",
        "host=lower",
        "Host = spaced",
        "Host\ttabbed",
        "  Host   indented-ok  ",
        "Host *",
        "Host *.internal",
        "Host !blocked dev?",
        "Host mixed * good-after-star",
        "Host -oProxyCommand=evil",
        "Host \"quoted\"",
        "Host good\u{a0}bad",
        "Hostname not-an-alias",
        "HostKeyAlgorithms ssh-ed25519",
        "Match host build-box exec \"true\"",
        "    Host inside-match",
        "Include other.conf",
        "Host build-box",
        "Host user@box",
        "Host \u{e9}t\u{e9}",
        "Host",
        "Host #only-a-comment",
        "Host last.one",
    ];
    const SSH_ALIASES: [&str; 12] = [
        "build-box",
        "staging",
        "prod.example.com",
        "lower",
        "spaced",
        "tabbed",
        "indented-ok",
        "mixed",
        "good-after-star",
        "inside-match",
        "user@box",
        "last.one",
    ];

    // Host lines only: no wildcard, no negation, no other keyword, no option-shaped name; each name once, in order.
    #[test]
    fn ssh_config_aliases_only() {
        let text = SSH_CONFIG.join("\n");
        assert_eq!(parse_ssh_config(&text), SSH_ALIASES);
        assert_eq!(
            parse_ssh_config(&text.replace('\n', "\r\n")),
            SSH_ALIASES,
            "CRLF line ends"
        );
        assert!(parse_ssh_config("").is_empty());
        assert!(parse_ssh_config("User me\nHostName x\n").is_empty());

        // the same through a file in a temp folder (never the real home)
        let dir = temp_dir();
        let file = dir.path().join("config");
        std::fs::write(&file, text).unwrap();
        assert_eq!(read_ssh_aliases(&file), SSH_ALIASES);
    }

    #[test]
    fn ssh_config_reads_only_dot_ssh_config() {
        let home = temp_dir();
        let ssh = home.path().join(".ssh");
        assert_eq!(ssh_config_path(home.path()), ssh.join("config"));
        std::fs::create_dir(&ssh).unwrap();
        std::fs::write(
            ssh.join("config"),
            "Include other.conf\nHost from-config\nHost *\n",
        )
        .unwrap();
        std::fs::write(ssh.join("other.conf"), "Host from-include\n").unwrap();
        std::fs::write(ssh.join("known_hosts"), "Host from-known-hosts\n").unwrap();
        std::fs::write(ssh.join("id_ed25519"), "Host from-a-key\n").unwrap();
        assert_eq!(
            read_ssh_aliases(&ssh_config_path(home.path())),
            ["from-config"],
            "an Include is not followed and no other file of .ssh is read"
        );
    }

    #[test]
    fn ssh_aliases_of_a_missing_or_unreadable_file_are_empty() {
        let dir = temp_dir();
        assert!(read_ssh_aliases(&dir.path().join("none")).is_empty());
        assert!(
            read_ssh_aliases(dir.path()).is_empty(),
            "a folder where the file should be"
        );
    }

    #[test]
    fn ssh_config_is_read_leniently_and_only_up_to_a_limit() {
        let dir = temp_dir();
        let file = dir.path().join("config");
        // not UTF-8: the bad bytes cost their own line, not the file
        std::fs::write(&file, b"Host ok\n\xff\xfe Host\nHost also-ok\n").unwrap();
        assert_eq!(read_ssh_aliases(&file), ["ok", "also-ok"]);
        // 1 MiB is far beyond any config; the rest of a huge (or endless) file is not read
        let mut big = String::from("Host early\n");
        big.push_str(&"#".repeat(1 << 20));
        big.push_str("\nHost late\n");
        std::fs::write(&file, big).unwrap();
        assert_eq!(read_ssh_aliases(&file), ["early"]);
    }

    // PROTOCOLS "Remote hosts" answer 1: the bytes `wsl.exe -l -q` printed on a real machine (UTF-16LE, no BOM, CRLF).
    #[test]
    fn parse_wsl_list_recorded_fixture() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote/wsl-l-q.utf16le.bin");
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(parse_wsl_list(&bytes), ["Ubuntu", "Ubuntu-22.04"]);
    }
}
