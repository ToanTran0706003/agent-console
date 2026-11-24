use ac_core::error::ErrorCode;
use ac_core::{events::NullSink, hosts::parse_wsl_list, model::HostKind, testing::temp_dir, Core};
use std::sync::Arc;

#[test]
fn parse_wsl_list_utf16() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/wsl-list.bin"
    ))
    .unwrap();
    assert_eq!(parse_wsl_list(&bytes), vec!["Ubuntu", "Ubuntu-22.04"]);
    assert_eq!(parse_wsl_list(b"Debian\nDebian\n"), vec!["Debian"]);
    assert!(parse_wsl_list(b"").is_empty());
    // Docker Desktop's own two distros are never a host (any case); a name that only starts with theirs is an ordinary
    // distro, and so is one that merely contains it
    assert_eq!(
        parse_wsl_list(&utf16le(
            "docker-desktop\r\nUbuntu\r\nDocker-Desktop-Data\r\ndocker-desktop-data\r\nmy-docker-desktop\r\nDOCKER-DESKTOP\r\ndocker-desktop2\r\ndocker-desktop-custom\r\n"
        )),
        [
            "Ubuntu",
            "my-docker-desktop",
            "docker-desktop2",
            "docker-desktop-custom"
        ]
    );
}

// S-SB-2: rows of Docker Desktop's distros that an earlier version of the app already stored are not listed
#[test]
fn list_hides_docker_desktop_rows_already_in_the_db() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    for distro in [
        "docker-desktop",
        "Docker-Desktop-Data",
        "Ubuntu",
        "docker-desktop2",
    ] {
        core.db
            .conn()
            .execute(
                "INSERT INTO hosts(id, kind, name, distro, enabled) VALUES (?1, 'wsl', ?2, ?2, 0)",
                rusqlite::params![format!("wsl:{distro}"), distro],
            )
            .unwrap();
    }
    let ids: Vec<_> = core
        .hosts
        .list()
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect();
    assert_eq!(ids, ["local", "wsl:docker-desktop2", "wsl:Ubuntu"]);
}

// S-SB-2
#[test]
fn local_host_always_exists() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let hosts = core.hosts.list().unwrap();
    assert_eq!(hosts[0].id, "local");
    assert_eq!(hosts[0].kind, HostKind::Local);
    assert!(hosts[0].enabled);
}

// S-VM-8
#[test]
fn remove_host_deletes_only_an_unreferenced_remote_row() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let host = core.hosts.add_ssh("fixture").unwrap();
    assert!(core.hosts.remove("local").is_err());
    core.db.conn().execute_batch(
        "INSERT INTO projects(id,name,root_path,kind,color,created_at) VALUES ('p','p','C:/fixture','repo','red','t');
         INSERT INTO repos(id,project_id,name,path,default_branch) VALUES ('r','p','r','C:/fixture','main');",
    ).unwrap();
    assert!(core
        .hosts
        .set_repo_path("r", &host.id, Some("/outside/../fixture"))
        .is_err());
    core.hosts
        .set_repo_path("r", &host.id, Some("/fixture"))
        .unwrap();
    assert_eq!(
        core.hosts.repo_path("r", &host.id).unwrap().as_deref(),
        Some("/fixture")
    );
    assert!(matches!(
        core.hosts.remove(&host.id),
        Err(ac_core::CoreError::Coded {
            code: ErrorCode::HostInUse,
            ..
        })
    ));
    core.hosts.set_repo_path("r", &host.id, None).unwrap();
    core.db.conn().execute(
        "INSERT INTO sessions(id,project_id,host_id,title,creature,agent,mode,state,created_at,updated_at)
         VALUES ('s','p',?1,'Fixture','triton','claude','chat','sleeping','t','t')",
        [&host.id],
    ).unwrap();
    assert!(matches!(
        core.hosts.remove(&host.id),
        Err(ac_core::CoreError::Coded {
            code: ErrorCode::HostInUse,
            ..
        })
    ));
    assert_eq!(core.hosts.list().unwrap().len(), 2);
    core.db
        .conn()
        .execute("DELETE FROM sessions WHERE id = 's'", [])
        .unwrap();
    core.hosts.remove(&host.id).unwrap();
    assert_eq!(core.hosts.list().unwrap().len(), 1);
    let projects: i64 = core
        .db
        .conn()
        .query_row("SELECT count(*) FROM projects", [], |row| row.get(0))
        .unwrap();
    assert_eq!(projects, 1);
}
// S-SB-2
#[test]
fn detect_adds_disabled_wsl_hosts_once() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    let out = "Ubuntu\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<u8>>();
    core.hosts.detect_with(Some(out.clone())).unwrap();
    let hosts = core.hosts.detect_with(Some(out)).unwrap();
    let wsl: Vec<_> = hosts.iter().filter(|h| h.kind == HostKind::Wsl).collect();
    assert_eq!(wsl.len(), 1);
    assert_eq!(wsl[0].id, "wsl:Ubuntu");
    assert!(!wsl[0].enabled);
}

#[test]
fn detect_without_wsl_is_empty() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    assert_eq!(core.hosts.detect_with(None).unwrap().len(), 1);
}

// Extras beyond the plan.
fn utf16le(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

#[test]
fn parse_wsl_list_handles_what_wsl_exe_really_prints() {
    // no BOM, CRLF, a trailing blank line: the bytes `wsl.exe -l -q` writes
    assert_eq!(
        parse_wsl_list(&utf16le("Ubuntu\r\nUbuntu-22.04\r\n")),
        ["Ubuntu", "Ubuntu-22.04"]
    );
    // the same with a BOM, and the UTF-8 forms a test or another tool might give
    assert_eq!(parse_wsl_list(&utf16le("\u{feff}Debian\r\n")), ["Debian"]);
    assert_eq!(
        parse_wsl_list("\u{feff}Debian\r\nKali\r\n".as_bytes()),
        ["Debian", "Kali"]
    );
    assert_eq!(
        parse_wsl_list(b"a"),
        ["a"],
        "one byte is text, not half a UTF-16 unit"
    );
}

#[test]
fn detect_keeps_what_the_user_enabled_and_lists_this_computer_first() {
    let d = temp_dir();
    let core = Core::open(d.path(), Arc::new(NullSink)).unwrap();
    core.hosts
        .detect_with(Some(utf16le("Ubuntu\r\nAlpine\r\n")))
        .unwrap();
    core.db
        .conn()
        .execute("UPDATE hosts SET enabled = 1 WHERE id = 'wsl:Ubuntu'", [])
        .unwrap();
    let hosts = core.hosts.detect_with(Some(utf16le("Ubuntu\r\n"))).unwrap();
    let ids: Vec<_> = hosts.iter().map(|h| h.id.as_str()).collect();
    assert_eq!(
        ids,
        ["local", "wsl:Alpine", "wsl:Ubuntu"],
        "this computer first, then by name"
    );
    assert!(
        hosts[2].enabled,
        "detecting again does not switch a host off"
    );
    assert_eq!(hosts[2].distro.as_deref(), Some("Ubuntu"));
}
