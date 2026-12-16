#[test]
#[ignore = "BUG-core-b-01: a full remote disk disappears when available space is negative"]
fn remote_overcommitted_disk_stays_visible() {
    let disks = ac_core::monitor::remote::parse_df("/dev/sda1 1048576 1047552 -4096 101% /");
    assert_eq!(disks.len(), 1);
    assert_eq!(disks[0].free_gb, 0.0);
}

#[cfg(feature = "testing")]
#[test]
#[ignore = "BUG-core-b-02: a tag sharing a branch name makes the picker offer a new branch"]
fn branch_picker_round_trips_a_branch_with_a_tag() {
    use ac_core::git::worktree::{list_branches, pick_branch, PickedBranch};

    let repo = ac_core::testing::TestRepo::new();
    ac_core::git::run_git(&repo.path, &["tag", "develop"]).unwrap();
    let branches = list_branches(&repo.path).unwrap();
    for name in branches {
        let picked = pick_branch(&repo.path, &name).unwrap();
        assert!(matches!(picked, PickedBranch::Local), "{name}");
    }
}

#[test]
#[ignore = "BUG-core-b-03: remote mount names lose consecutive spaces"]
fn remote_disk_mount_preserves_internal_spaces() {
    let disks = ac_core::monitor::remote::parse_df("/dev/sdb1 1000 100 900 10% /mnt/a  b");
    assert_eq!(disks[0].mount, "/mnt/a  b");
}

#[test]
#[ignore = "BUG-core-b-04: malformed listener addresses reach the port picker"]
fn port_list_drops_an_invalid_ip() {
    let ports = ac_core::hosts::ports::parse_ss_ltn("LISTEN 0 128 999.1.2.3:8080 0.0.0.0:*");
    assert!(ports.is_empty(), "{ports:?}");
}

#[test]
#[ignore = "BUG-core-b-05: one pending Ubuntu update is reported as unknown"]
fn health_reads_singular_update_count() {
    let text = "@@boot\n@@os\n@@reboot\n0\n@@updates\n1 update can be applied immediately.\n@@failed\n@@df\n@@end";
    let health = ac_core::hosts::health::parse_health(text).unwrap();
    assert_eq!(health.updates, Some(1));
}

#[test]
#[ignore = "BUG-core-b-06: health accepts two reports as one stale reading"]
fn health_rejects_repeated_complete_sections() {
    let report = "@@boot\n@@os\n@@reboot\n0\n@@updates\n@@failed\n@@df\n@@end\n";
    assert!(ac_core::hosts::health::parse_health(&report.repeat(2)).is_none());
}

#[cfg(feature = "testing")]
#[test]
#[ignore = "BUG-core-b-07: migration deletes a manually named database copy"]
fn migration_preserves_manual_database_copies() {
    use ac_core::db::Db;
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("agent-console.db");
    drop(Db::open_at_version(&db, 22));
    let backups = dir.path().join("db-backups");
    fs::create_dir(&backups).unwrap();
    let manual = backups.join("agent-console-v22-manual.db");
    fs::copy(&db, &manual).unwrap();
    fs::File::options()
        .write(true)
        .open(&manual)
        .unwrap()
        .set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    for n in 1..=2 {
        let name = format!("agent-console-v{n}-20260101-000000.db");
        fs::copy(&db, backups.join(name)).unwrap();
    }
    drop(Db::open(&db).unwrap());
    assert!(manual.exists(), "migration removed a manual copy");
}

#[test]
#[ignore = "BUG-core-b-08: an accepted branch prefix prevents worktree creation"]
fn branch_prefix_rejects_a_leading_dash() {
    assert!(ac_core::projects::branch_prefix_check("-topic").is_some());
}

#[test]
#[ignore = "BUG-core-b-09: settings persist a permission timeout that cannot become a deadline"]
fn settings_reject_unrepresentable_permission_deadline() {
    use ac_core::{db::Db, events::NullSink, model::SettingsPatch, settings::SettingsService};
    use std::sync::Arc;

    let db = Arc::new(Db::open_in_memory().unwrap());
    let service = SettingsService::new(db, Arc::new(NullSink));
    let patch = SettingsPatch {
        permission_timeout_secs: Some(1_000_000_000_000_000),
        ..Default::default()
    };
    assert!(service.set(patch).is_err());
}
