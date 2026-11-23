use ac_core::meeting::evidence::{
    deliver, evidence_dir, local_repo_path, meeting_dir, read_source, safe_name, stage, staged_dir,
    sweep_orphans, MAX_FILE_BYTES, MAX_IMAGE_BYTES, MAX_PER_MESSAGE,
};
use ac_core::model::FileBody;
use ac_core::testing::extend_sparse;
use std::{fs, path::Path};
use tempfile::tempdir;

fn paths(files: &[&Path]) -> Vec<String> {
    files.iter().map(|p| p.to_str().unwrap().into()).collect()
}

fn sparse(path: &Path, len: u64) {
    extend_sparse(&fs::File::create(path).unwrap(), len).unwrap();
}

// S-MEET-9
#[test]
fn attachment_source_edit_does_not_change_the_copy() {
    let temp = tempdir().unwrap();
    let app = temp.path().join("app");
    fs::create_dir(&app).unwrap();
    let source = temp.path().join("requirements.txt");
    fs::write(&source, "original").unwrap();
    let files = stage(&app, "m1", &paths(&[&source])).unwrap();
    fs::write(&source, "changed").unwrap();
    deliver(&app, "m1", &files).unwrap();
    let path = evidence_dir(&app, "m1").join(&files[0].name);
    assert_eq!(fs::read_to_string(path).unwrap(), "original");
    assert_eq!(fs::read_to_string(source).unwrap(), "changed");
    deliver(&app, "m1", &files).unwrap();
}

// S-MEET-9
#[test]
fn stage_is_all_or_nothing_and_leaves_no_orphan() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("sample.txt");
    fs::write(&source, "sample").unwrap();
    let missing = temp.path().join("missing.txt");
    assert!(stage(temp.path(), "m1", &paths(&[&source, &missing])).is_err());
    assert!(!meeting_dir(temp.path(), "m1").exists());
    assert!(stage(temp.path(), "../outside", &paths(&[&source])).is_err());
    assert!(stage(temp.path(), "NUL", &paths(&[&source])).is_err());
}

// S-MEET-9
#[test]
fn evidence_prefix_reads_the_evidence_folder_only() {
    let temp = tempdir().unwrap();
    let repo = temp.path().join("repo");
    let evidence = temp.path().join("evidence");
    fs::create_dir_all(repo.join("evidence")).unwrap();
    fs::create_dir(&evidence).unwrap();
    fs::write(repo.join("info.txt"), "repo").unwrap();
    fs::write(repo.join("evidence/info.txt"), "wrong").unwrap();
    fs::write(evidence.join("info.txt"), "evidence").unwrap();
    for (path, text) in [("info.txt", "repo"), ("evidence/info.txt", "evidence")] {
        let result = read_source(&repo, &evidence, path).unwrap();
        assert_eq!(result.path, path);
        assert_eq!(result.body, FileBody::Text { text: text.into() });
    }
    fs::remove_file(evidence.join("info.txt")).unwrap();
    assert!(read_source(&repo, &evidence, "evidence/info.txt").is_err());
}

fn try_directory_link(link: &Path, target: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd.exe")
            .args(["/D", "/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .creation_flags(0x0800_0000)
            .output()
            .is_ok_and(|result| result.status.success())
    }
    #[cfg(not(windows))]
    std::os::unix::fs::symlink(target, link).is_ok()
}

// S-MEET-9
#[test]
fn source_cannot_escape_repo_via_dotdot_absolute_or_link() {
    let temp = tempdir().unwrap();
    let repo = temp.path().join("repo");
    let outside = temp.path().join("outside");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret"), "canary").unwrap();
    assert!(read_source(&repo, &outside, "../outside/secret").is_err());
    assert!(read_source(&repo, &outside, "evidence/../outside/secret").is_err());
    assert!(read_source(&repo, &outside, outside.join("secret").to_str().unwrap()).is_err());
    assert!(read_source(&repo, &outside, "evidence/secret:stream").is_err());
    if try_directory_link(&repo.join("link"), &outside) {
        assert!(read_source(&repo, &outside, "link/secret").is_err());
        assert!(read_source(&repo, &repo.join("link"), "evidence/secret").is_err());
    } else {
        eprintln!("fixture cannot create a directory link");
    }
}

// S-MEET-9
#[test]
fn safe_name_blocks_reserved_and_stream_names() {
    for original in [
        "CON",
        "NUL.txt",
        "COM1",
        "LPT².pdf",
        "a:b",
        "x.",
        r"..\x",
        "",
        "a?b",
    ] {
        let name = safe_name(original);
        assert_ne!(name, original);
        assert!(!name.is_empty());
        assert!(!name.contains([':', '/', '\\', '?']));
        assert!(!name.ends_with(['.', ' ']));
    }
    let long = format!("{}.md", "あ".repeat(300));
    let name = safe_name(&long);
    assert!(name.chars().count() <= 100);
    assert!(name.ends_with(".md"));
}

// S-MEET-18
#[test]
fn limits_reject_before_any_copy() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let good = root.join("good.txt");
    fs::write(&good, "sample").unwrap();
    assert!(stage(
        root,
        "m1",
        &vec![good.to_str().unwrap().into(); MAX_PER_MESSAGE + 1]
    )
    .is_err());
    let large = root.join("large.txt");
    let image = root.join("image.png");
    let binary = root.join("binary.dat");
    sparse(&large, MAX_FILE_BYTES + 1);
    sparse(&image, MAX_IMAGE_BYTES + 1);
    fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();
    for invalid in [&large, &image, &binary, root, &root.join("missing")] {
        assert!(stage(root, "m1", &paths(&[&good, invalid])).is_err());
    }
    let medium = root.join("medium.txt");
    sparse(&medium, 9 * 1024 * 1024);
    assert!(stage(root, "m1", &paths(&[medium.as_path(); 4])).is_err());
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&good)
            .unwrap();
        assert!(stage(root, "m1", &paths(&[&good])).is_err());
        drop(locked);
    }
    assert!(!meeting_dir(root, "m1").exists());
}

// S-MEET-3
#[test]
fn staged_files_are_not_in_evidence_until_delivered() {
    let temp = tempdir().unwrap();
    let source = temp.path().join("demo.md");
    fs::write(&source, "sample").unwrap();
    let first = stage(temp.path(), "m1", &paths(&[&source])).unwrap();
    let second = stage(temp.path(), "m1", &paths(&[&source])).unwrap();
    assert_ne!(first[0].id, second[0].id);
    assert_ne!(first[0].name, second[0].name);
    for file in [&first[0], &second[0]] {
        assert!(staged_dir(temp.path(), "m1").join(&file.name).exists());
        assert!(!evidence_dir(temp.path(), "m1").join(&file.name).exists());
    }
    deliver(temp.path(), "m1", &first).unwrap();
    assert!(evidence_dir(temp.path(), "m1")
        .join(&first[0].name)
        .is_file());
    assert!(!staged_dir(temp.path(), "m1").join(&first[0].name).exists());
    assert!(staged_dir(temp.path(), "m1")
        .join(&second[0].name)
        .is_file());
}

// S-MEET-2
#[test]
fn windows_path_forms_are_refused_for_a_repository() {
    let temp = tempdir().unwrap();
    let repo = temp.path().join("repo");
    let data = temp.path().join("data");
    fs::create_dir(&repo).unwrap();
    fs::create_dir(&data).unwrap();
    assert!(local_repo_path(&repo, &data).is_ok());
    for invalid in [
        r"\\host\share",
        r"\\?\C:\x",
        r"\\?\UNC\h\s",
        r"\\wsl$\d\p",
        r"\\wsl.localhost\d\p",
        r"C:foo",
        "relative",
    ] {
        assert!(
            local_repo_path(Path::new(invalid), &data).is_err(),
            "{invalid}"
        );
    }
}

// S-MEET-2
#[test]
fn data_dir_inside_the_repo_is_refused() {
    let temp = tempdir().unwrap();
    let child = temp.path().join("profile");
    fs::create_dir(&child).unwrap();
    assert!(local_repo_path(temp.path(), &child).is_err());
    assert!(local_repo_path(temp.path(), temp.path()).is_err());
}

// S-MEET-12
#[test]
fn sweep_removes_only_folders_without_a_row() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let known = meeting_dir(root, "known");
    let orphan = meeting_dir(root, "orphan");
    fs::create_dir_all(&known).unwrap();
    fs::create_dir_all(&orphan).unwrap();
    let outsider = root.join("unrelated");
    fs::create_dir(&outsider).unwrap();
    fs::write(outsider.join("keep"), "canary").unwrap();
    fs::write(known.join("keep"), "keep").unwrap();
    let linked = try_directory_link(&orphan.join("link"), &outsider);
    if linked {
        assert!(orphan.join("link/keep").is_file());
    }
    assert_eq!(sweep_orphans(root, &["known".into()]).unwrap(), 1);
    assert!(known.join("keep").is_file());
    assert!(outsider.join("keep").is_file());
    assert!(!orphan.exists());
}

// S-MEET-9
#[test]
fn staging_standard_folders_reject_destinations_redirected_outside_app_data() {
    let temp = tempdir().unwrap();
    let root = temp.path();
    let outsider = root.join("outside");
    fs::create_dir(&outsider).unwrap();
    let input = root.join("sample.txt");
    fs::write(&input, "sample").unwrap();
    let meeting = meeting_dir(root, "m1");
    fs::create_dir_all(&meeting).unwrap();
    if !try_directory_link(&meeting.join("staged"), &outsider) {
        eprintln!("fixture cannot create a directory link");
        return;
    }
    assert!(stage(root, "m1", &paths(&[&input])).is_err());
    assert_eq!(outsider.read_dir().unwrap().count(), 0);
}
