//! The Files tab's reads: entries with Git ignore flags, one file for the viewer, the filter's matches.
use std::path::Path;

use ac_core::agents::b64::b64_encode;
use ac_core::files::{
    find_files, list_dir, read_file, MAX_FILE_BYTES, MAX_IMAGE_BYTES, MAX_MATCHES,
};
use ac_core::git::run_git;
use ac_core::model::{FileBody, FileEntry, FileKind};
use ac_core::testing::{temp_dir, TestRepo};

fn write(root: &Path, rel: &str, content: impl AsRef<[u8]>) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn names(entries: &[FileEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

// S-DT-4
#[test]
fn a_folder_lists_folders_first_then_files_by_name_and_never_the_git_folder() {
    let r = TestRepo::new();
    write(&r.path, "src/a.rs", "fn a() {}\n");
    write(&r.path, "docs/x.md", "# x\n");
    write(&r.path, "Zed.txt", "z");
    write(&r.path, "apple.txt", "a");
    let root = list_dir(&r.path, "").unwrap();
    assert_eq!(
        names(&root),
        ["docs", "src", "apple.txt", "README.md", "Zed.txt"]
    );
    assert_eq!(root[0].kind, FileKind::Dir);
    assert_eq!(root[2].kind, FileKind::File);
}

// S-DT-4
#[test]
fn a_subfolder_lists_its_entries_with_paths_from_the_root_using_slashes() {
    let r = TestRepo::new();
    write(&r.path, "src/queries/orders.sql", "select 1");
    write(&r.path, "src/main.rs", "fn main() {}");
    let src = list_dir(&r.path, "src").unwrap();
    assert_eq!(
        src.iter()
            .map(|e| (e.path.as_str(), e.kind))
            .collect::<Vec<_>>(),
        [
            ("src/queries", FileKind::Dir),
            ("src/main.rs", FileKind::File)
        ]
    );
    let queries = list_dir(&r.path, "src/queries").unwrap();
    assert_eq!(queries[0].path, "src/queries/orders.sql");
    // a trailing slash names the same folder
    assert_eq!(list_dir(&r.path, "src/").unwrap(), src);
}

// S-DT-4, S-SE-8
#[test]
fn s_se_8_gitignored_entries_are_listed_with_flags_including_subfolders() {
    let r = TestRepo::new();
    write(&r.path, ".gitignore", "dist/\n*.log\n.env\n");
    write(&r.path, "dist/debug/app.exe", "x");
    write(&r.path, "build.log", "x");
    write(&r.path, "src/run.log", "x");
    write(&r.path, "src/keep.rs", "x");
    write(&r.path, ".env", "SECRET=1");
    write(&r.path, "untracked.txt", "x");
    let root = list_dir(&r.path, "").unwrap();
    assert_eq!(
        names(&root),
        [
            "dist",
            "src",
            ".env",
            ".gitignore",
            "build.log",
            "README.md",
            "untracked.txt"
        ]
    );
    for entry in &root {
        assert_eq!(
            serde_json::to_value(entry).unwrap()["ignored"],
            matches!(entry.name.as_str(), "dist" | ".env" | "build.log"),
            "{}",
            entry.path
        );
    }
    let src = list_dir(&r.path, "src").unwrap();
    assert_eq!(names(&src), ["keep.rs", "run.log"]);
    assert_eq!(serde_json::to_value(&src[0]).unwrap()["ignored"], false);
    assert_eq!(serde_json::to_value(&src[1]).unwrap()["ignored"], true);
    let dist = list_dir(&r.path, "dist").unwrap();
    assert_eq!(serde_json::to_value(&dist[0]).unwrap()["ignored"], true);
}

// S-SE-8
#[test]
fn s_se_8_non_repo_entries_are_not_ignored_and_legacy_entries_default_to_false() {
    let dir = temp_dir();
    write(dir.path(), ".gitignore", "dist/\n*.log\n");
    write(dir.path(), "dist/bundle.js", "x");
    write(dir.path(), "build.log", "x");
    let entries = list_dir(dir.path(), "").unwrap();
    assert_eq!(names(&entries), ["dist", ".gitignore", "build.log"]);
    for entry in entries {
        assert_eq!(serde_json::to_value(entry).unwrap()["ignored"], false);
    }
    let legacy: FileEntry = serde_json::from_value(serde_json::json!({
        "name": "a.txt", "path": "a.txt", "kind": "file"
    }))
    .unwrap();
    assert_eq!(serde_json::to_value(legacy).unwrap()["ignored"], false);
}

// S-SE-8: the pattern-only first pass must not decide a folder; asked with the index, one holding a tracked file is not ignored
#[test]
fn a_folder_holding_a_tracked_file_is_not_ignored_even_when_a_pattern_matches_it() {
    let r = TestRepo::new();
    write(
        &r.path,
        ".gitignore",
        "build/
",
    );
    write(&r.path, "build/keep.txt", "x");
    run_git(&r.path, &["add", "-f", "build/keep.txt"]).unwrap();
    write(&r.path, "build/out.bin", "x");
    let flag = |entry: &FileEntry| serde_json::to_value(entry).unwrap()["ignored"].clone();
    let root = list_dir(&r.path, "").unwrap();
    assert_eq!(
        flag(root.iter().find(|e| e.name == "build").unwrap()),
        false
    );
    for entry in list_dir(&r.path, "build").unwrap() {
        assert_eq!(flag(&entry), entry.name == "out.bin", "{}", entry.path);
    }
}

// S-DT-4
#[test]
fn a_tracked_file_stays_listed_even_when_a_pattern_would_ignore_it() {
    let r = TestRepo::new();
    write(&r.path, ".gitignore", "*.log\n");
    write(&r.path, "forced.log", "x");
    run_git(&r.path, &["add", "-f", "forced.log"]).unwrap();
    let entries = list_dir(&r.path, "").unwrap();
    let tracked = entries
        .iter()
        .find(|entry| entry.name == "forced.log")
        .unwrap();
    assert_eq!(serde_json::to_value(tracked).unwrap()["ignored"], false);
}

// S-DT-4
#[test]
fn a_folder_that_is_not_a_repository_lists_everything_but_a_dot_git_entry() {
    let dir = temp_dir();
    write(dir.path(), "notes/a.txt", "a");
    write(dir.path(), "node_modules/x/index.js", "x");
    write(dir.path(), ".git", "gitdir: elsewhere"); // a worktree's `.git` is a file
    assert_eq!(
        names(&list_dir(dir.path(), "").unwrap()),
        ["node_modules", "notes"]
    );
}

// S-DT-4
#[test]
fn a_missing_or_file_path_is_not_a_folder() {
    let r = TestRepo::new();
    assert!(list_dir(&r.path, "nope").is_err());
    let err = list_dir(&r.path, "README.md").unwrap_err().to_string();
    assert!(err.contains("not a folder"), "{err}");
}

// S-DT-7
#[test]
fn nothing_outside_the_folder_can_be_listed_or_read() {
    let r = TestRepo::new();
    let outside = r.dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    write(&outside, "secret.txt", "top secret");
    for escape in [
        "..",
        "../outside",
        "../outside/secret.txt",
        "src/../../outside",
        "C:\\Windows\\win.ini",
        "C:/Windows",
        "/etc/passwd",
        "\\\\server\\share\\x",
    ] {
        let listed = list_dir(&r.path, escape);
        let read = read_file(&r.path, escape);
        assert!(listed.is_err(), "listed {escape}");
        assert!(read.is_err(), "read {escape}");
        let message = read.unwrap_err().to_string();
        assert!(message.contains("inside"), "{escape}: {message}");
    }
}

// S-DT-7
#[cfg(windows)]
#[test]
fn a_junction_inside_the_folder_that_leads_out_of_it_is_refused() {
    let r = TestRepo::new();
    let outside = r.dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    write(&outside, "secret.txt", "top secret");
    let made = ac_core::proc::cmd("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(r.path.join("link"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    assert!(read_file(&r.path, "link/secret.txt").is_err());
    assert!(list_dir(&r.path, "link").is_err());
}

// S-DT-7
#[test]
fn a_text_file_is_read_whole_and_a_bom_is_not_part_of_it() {
    let r = TestRepo::new();
    write(&r.path, "src/a.txt", "dòng một\nline two\n");
    let read = read_file(&r.path, "src/a.txt").unwrap();
    assert_eq!(read.path, "src/a.txt");
    assert_eq!(read.size, "dòng một\nline two\n".len() as u64);
    assert_eq!(
        read.body,
        FileBody::Text {
            text: "dòng một\nline two\n".into()
        }
    );
    write(&r.path, "bom.txt", b"\xEF\xBB\xBFhello");
    assert_eq!(
        read_file(&r.path, "bom.txt").unwrap().body,
        FileBody::Text {
            text: "hello".into()
        }
    );
    write(&r.path, "empty.txt", "");
    assert_eq!(
        read_file(&r.path, "empty.txt").unwrap().body,
        FileBody::Text {
            text: String::new()
        }
    );
}

// S-DT-7
#[test]
fn a_file_with_nul_bytes_is_binary_and_one_over_a_megabyte_is_too_large() {
    let r = TestRepo::new();
    write(&r.path, "tool.exe", b"MZ\x90\0\x03\0\0\0");
    assert_eq!(
        read_file(&r.path, "tool.exe").unwrap().body,
        FileBody::Binary
    );
    let limit = MAX_FILE_BYTES as usize;
    write(&r.path, "exactly.txt", vec![b'a'; limit]);
    assert!(matches!(
        read_file(&r.path, "exactly.txt").unwrap().body,
        FileBody::Text { .. }
    ));
    write(&r.path, "big.txt", vec![b'a'; limit + 1]);
    let big = read_file(&r.path, "big.txt").unwrap();
    assert_eq!(big.body, FileBody::TooLarge);
    assert_eq!(big.size, MAX_FILE_BYTES + 1, "the size is still told");
}

// S-DT-7
#[test]
fn a_folder_or_a_missing_path_is_not_a_file() {
    let r = TestRepo::new();
    write(&r.path, "src/a.rs", "x");
    let dir = read_file(&r.path, "src").unwrap_err().to_string();
    assert!(dir.contains("not a file"), "{dir}");
    let missing = read_file(&r.path, "src/none.rs").unwrap_err().to_string();
    assert!(missing.contains("not found"), "{missing}");
}

// S-DT-5
#[test]
fn the_filter_matches_any_part_of_a_path_ignoring_case_and_sorts_the_result() {
    let r = TestRepo::new();
    write(&r.path, "src/queries/Orders.sql", "x");
    write(&r.path, "src/queries/report.sql", "x");
    write(&r.path, "docs/ghi chú truy vấn.md", "x");
    let sql = find_files(&r.path, "SQL").unwrap();
    assert_eq!(
        sql.paths,
        ["src/queries/Orders.sql", "src/queries/report.sql"]
    );
    assert!(!sql.truncated);
    // a folder name matches the files under it
    assert_eq!(
        find_files(&r.path, "queries").unwrap().paths,
        ["src/queries/Orders.sql", "src/queries/report.sql"]
    );
    assert_eq!(
        find_files(&r.path, "chú").unwrap().paths,
        ["docs/ghi chú truy vấn.md"]
    );
    assert!(find_files(&r.path, "zzz").unwrap().paths.is_empty());
    assert!(find_files(&r.path, "  ").unwrap().paths.is_empty());
}

// S-DT-5
#[test]
fn the_filter_skips_ignored_and_deleted_files_and_stops_at_the_limit() {
    let r = TestRepo::new();
    write(&r.path, ".gitignore", "target/\n");
    write(&r.path, "target/out.txt", "x");
    r.commit_file("old.txt", "x");
    std::fs::remove_file(r.path.join("old.txt")).unwrap();
    write(&r.path, "new.txt", "x");
    let found = find_files(&r.path, "t").unwrap().paths;
    assert!(found.contains(&"new.txt".to_string()), "{found:?}");
    assert!(
        !found
            .iter()
            .any(|p| p.starts_with("target/") || p == "old.txt"),
        "{found:?}"
    );
    for n in 0..MAX_MATCHES + 5 {
        write(&r.path, &format!("many/file{n:04}.txt"), "x");
    }
    let many = find_files(&r.path, "file").unwrap();
    assert_eq!(many.paths.len(), MAX_MATCHES);
    assert!(many.truncated);
}

// S-DT-5
#[test]
fn the_filter_walks_a_folder_that_is_not_a_repository() {
    let dir = temp_dir();
    write(dir.path(), "notes/ideas.txt", "x");
    write(dir.path(), ".git", "gitdir: elsewhere");
    assert_eq!(
        find_files(dir.path(), "idea").unwrap().paths,
        ["notes/ideas.txt"]
    );
    assert!(
        find_files(dir.path(), "git").unwrap().paths.is_empty(),
        "the .git entry is not a match"
    );
}

// S-DT-5
#[test]
fn safety_filter_preserves_leading_space_in_first_git_path() {
    let r = TestRepo::new();
    r.commit_file(" leading.txt", "keep");
    assert_eq!(
        find_files(&r.path, "leading").unwrap().paths,
        [" leading.txt"]
    );
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xff\xff?\0\x05\xfe\x02\xfe\xdc\xccY\xe7\0\0\0\0IEND\xaeB`\x82";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0\x01\x01\0\0\x01\0\x01\0\0\xff\xd9";
const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\xff\xff\xff\0\0\0!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";
const WEBP: &[u8] =
    b"RIFF\x1a\0\0\0WEBPVP8L\x0d\0\0\0\x2f\0\0\0\x10\x07\x10\x11\x11\x88\x88\xfe\x07\0";
const SVG: &str = "<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>\n";
const EVIL_SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"alert(1)\"><script>window.__pwned = 1</script><circle r=\"4\"/></svg>";

fn bmp() -> Vec<u8> {
    let mut b = b"BM".to_vec();
    b.extend(30u32.to_le_bytes()); // file size
    b.extend([0; 4]);
    b.extend(26u32.to_le_bytes()); // where the pixels start
    b.extend(12u32.to_le_bytes()); // BITMAPCOREHEADER
    b.extend([1, 0, 1, 0, 1, 0, 24, 0]); // 1 x 1, one plane, 24 bits
    b.extend([0xff, 0, 0, 0]);
    b
}

fn ico() -> Vec<u8> {
    let mut b = vec![0, 0, 1, 0, 1, 0]; // one icon
    b.extend([1, 1, 0, 0, 1, 0, 32, 0]); // 1 x 1, no palette, one plane, 32 bits
    b.extend(4u32.to_le_bytes());
    b.extend(22u32.to_le_bytes()); // the data starts right after the entry
    b.extend([1, 2, 3, 4]);
    b
}

fn image(mime: &str, bytes: &[u8]) -> FileBody {
    FileBody::Image {
        mime: mime.into(),
        data: b64_encode(bytes),
    }
}

// S-DT-9
#[test]
fn a_picture_is_told_by_its_first_bytes_never_by_its_name() {
    let r = TestRepo::new();
    for (bytes, mime) in [
        (PNG.to_vec(), "image/png"),
        (JPEG.to_vec(), "image/jpeg"),
        (GIF.to_vec(), "image/gif"),
        (WEBP.to_vec(), "image/webp"),
        (bmp(), "image/bmp"),
        (ico(), "image/x-icon"),
    ] {
        // a wrong extension, none, or a different case: the bytes decide
        for name in ["photo.dat", "NOEXT", "SHOUT.TXT"] {
            write(&r.path, name, &bytes);
            let read = read_file(&r.path, name).unwrap();
            assert_eq!(read.size, bytes.len() as u64, "{mime} as {name}");
            assert_eq!(read.body, image(mime, &bytes), "{mime} as {name}");
        }
    }
}

// S-DT-9
#[test]
fn a_picture_name_without_picture_bytes_is_not_a_picture() {
    let r = TestRepo::new();
    write(&r.path, "fake.png", "just some words\n");
    assert_eq!(
        read_file(&r.path, "fake.png").unwrap().body,
        FileBody::Text {
            text: "just some words\n".into()
        }
    );
    write(&r.path, "blob.jpg", b"\x01\x02\0\x03");
    assert_eq!(
        read_file(&r.path, "blob.jpg").unwrap().body,
        FileBody::Binary
    );
    // the magic bytes of a bmp are two letters: the rest of the header has to make sense too
    write(&r.path, "notes.bmp", b"BM is a short note, not a picture\n");
    assert!(matches!(
        read_file(&r.path, "notes.bmp").unwrap().body,
        FileBody::Text { .. }
    ));
    // and a file of zeros that merely starts like an icon directory
    write(&r.path, "zeros.ico", [0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        read_file(&r.path, "zeros.ico").unwrap().body,
        FileBody::Binary
    );
}

// S-DT-9
#[test]
fn an_svg_is_a_picture_by_its_content_and_its_name_and_comes_back_untouched() {
    let r = TestRepo::new();
    write(&r.path, "logo.svg", SVG);
    let read = read_file(&r.path, "logo.svg").unwrap();
    assert_eq!(read.body, image("image/svg+xml", SVG.as_bytes()));
    assert_eq!(read.size, SVG.len() as u64);
    // a script inside it is not removed here: it is never run, because the UI only ever draws the bytes as an <img>
    write(&r.path, "evil.svg", EVIL_SVG);
    assert_eq!(
        read_file(&r.path, "evil.svg").unwrap().body,
        image("image/svg+xml", EVIL_SVG.as_bytes())
    );
    // a byte order mark, blank lines and a comment before the element are fine
    let framed = format!("\u{feff}\r\n  <!-- made by hand -->\n{SVG}");
    write(&r.path, "framed.SVG", &framed);
    assert_eq!(
        read_file(&r.path, "framed.SVG").unwrap().body,
        image("image/svg+xml", framed.as_bytes())
    );
}

// S-DT-9
#[test]
fn svg_markup_in_a_file_that_is_not_named_svg_or_is_not_svg_stays_text() {
    let r = TestRepo::new();
    write(&r.path, "page.html", SVG);
    write(&r.path, "snippet.md", SVG);
    write(&r.path, "words.svg", "hello, not markup\n");
    write(
        &r.path,
        "doc.svg",
        "<html><body>no vector here</body></html>",
    );
    for name in ["page.html", "snippet.md", "words.svg", "doc.svg"] {
        assert!(
            matches!(
                read_file(&r.path, name).unwrap().body,
                FileBody::Text { .. }
            ),
            "{name}"
        );
    }
}

// S-DT-9
#[test]
fn a_picture_up_to_20_mb_is_shown_and_a_bigger_one_is_too_large_with_its_size() {
    let r = TestRepo::new();
    let padded = |len: u64| {
        let mut bytes = PNG.to_vec();
        bytes.resize(len as usize, 0);
        bytes
    };
    write(&r.path, "exactly.png", padded(MAX_IMAGE_BYTES));
    let exact = read_file(&r.path, "exactly.png").unwrap();
    assert_eq!(exact.size, MAX_IMAGE_BYTES);
    assert!(matches!(exact.body, FileBody::Image { .. }));
    write(&r.path, "big.png", padded(MAX_IMAGE_BYTES + 1));
    let big = read_file(&r.path, "big.png").unwrap();
    assert_eq!(big.body, FileBody::TooLarge);
    assert_eq!(big.size, MAX_IMAGE_BYTES + 1, "the size is still told");
    // the 20 MB is for pictures only: a text file keeps its 1 MB, whatever its name
    write(
        &r.path,
        "words.png",
        vec![b'a'; MAX_FILE_BYTES as usize + 1],
    );
    assert_eq!(
        read_file(&r.path, "words.png").unwrap().body,
        FileBody::TooLarge
    );
}

// S-DT-7, S-DT-9
#[test]
fn a_picture_outside_the_folder_is_refused_as_any_other_file_is() {
    let r = TestRepo::new();
    let outside = r.dir.path().join("outside");
    write(&outside, "secret.png", PNG);
    write(&outside, "secret.svg", EVIL_SVG);
    write(&r.path, "inside.png", PNG);
    assert!(matches!(
        read_file(&r.path, "inside.png").unwrap().body,
        FileBody::Image { .. }
    ));
    let absolute = outside.join("secret.png").to_string_lossy().into_owned();
    for escape in [
        "../outside/secret.png",
        "../outside/secret.svg",
        "src/../../outside/secret.png",
        absolute.as_str(),
        "C:\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg",
        "\\\\server\\share\\x.png",
    ] {
        let message = read_file(&r.path, escape).unwrap_err().to_string();
        assert!(message.contains("inside"), "{escape}: {message}");
    }
}

// S-DT-7, S-DT-9
#[cfg(windows)]
#[test]
fn a_junction_that_leads_to_a_picture_outside_the_folder_is_refused() {
    let r = TestRepo::new();
    let outside = r.dir.path().join("outside");
    write(&outside, "secret.png", PNG);
    let made = ac_core::proc::cmd("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(r.path.join("link"))
        .arg(&outside)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let message = read_file(&r.path, "link/secret.png")
        .unwrap_err()
        .to_string();
    assert!(message.contains("inside"), "{message}");
}
