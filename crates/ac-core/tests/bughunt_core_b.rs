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
