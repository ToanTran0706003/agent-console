#[test]
#[ignore = "BUG-core-b-01: a full remote disk disappears when available space is negative"]
fn remote_overcommitted_disk_stays_visible() {
    let disks = ac_core::monitor::remote::parse_df("/dev/sda1 1048576 1047552 -4096 101% /");
    assert_eq!(disks.len(), 1);
    assert_eq!(disks[0].free_gb, 0.0);
}
