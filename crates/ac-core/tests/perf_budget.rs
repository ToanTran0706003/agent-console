//! Performance budget probes (docs/reviews/PERF.md). Ignored by default: run with
//! `cargo test -p ac-core --release --test perf_budget -- --ignored --nocapture --test-threads=1`.
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ac_core::agents::event::AgentEvent;
use ac_core::events::RecordingSink;
use ac_core::files::{find_files, list_dir};
use ac_core::git::run_git;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput};
use ac_core::sessions::runtime::NoopRuntime;
use ac_core::testing::{temp_dir, TestDir, TestRepo};
use ac_core::Core;

// A chat session starts its agent CLI on create: with `Core::open` each of the 500 sessions spawned the real
// `claude` from PATH (~300 MB each) and ran the machine out of memory (09:10 and 10:22, 18/11). Never spawn here.
fn open_core(dir: &Path) -> Core {
    Core::open_with_runtime(dir, RecordingSink::new(), Arc::new(NoopRuntime)).unwrap()
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn folder_core() -> (TestDir, TestDir, Core, String) {
    let data = temp_dir();
    let folder = temp_dir();
    let core = open_core(data.path());
    let project = core
        .projects
        .add(AddProjectInput {
            path: folder.path().to_string_lossy().into(),
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0);
    (data, folder, core, project.id)
}

#[test]
#[ignore]
fn perf_session_list_500() {
    let (_d, _f, core, project) = folder_core();
    for i in 0..500 {
        core.sessions
            .create(CreateSessionInput {
                project_id: project.clone(),
                name: Some(format!("s{i}")),
                ..Default::default()
            })
            .unwrap();
    }
    let t = Instant::now();
    let list = core.sessions.list().unwrap();
    println!(
        "PERF sessions.list 500: {:.1} ms ({} rows)",
        ms(t),
        list.len()
    );
    let t = Instant::now();
    let _ = serde_json::to_string(&list).unwrap();
    println!("PERF sessions.list 500 serialize: {:.1} ms", ms(t));
}

#[test]
#[ignore]
fn perf_transcript_5k() {
    let (_d, _f, core, project) = folder_core();
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: project,
            ..Default::default()
        })
        .unwrap();
    let t = Instant::now();
    for i in 0..5000 {
        let text = format!("message {i} {}", "lorem ipsum dolor sit amet ".repeat(8));
        let ev = if i % 2 == 0 {
            AgentEvent::UserMessage {
                text,
                attachments: vec![],
                steered: false,
            }
        } else {
            AgentEvent::AssistantText {
                id: format!("a{i}"),
                text,
            }
        };
        core.sessions.append_event(&s.id, ev).unwrap();
    }
    println!("PERF append 5k events: {:.1} ms", ms(t));
    let t = Instant::now();
    let newest = core.sessions.open(&s.id, 0).unwrap();
    println!(
        "PERF session_open 5k (newest page): {:.1} ms ({} items)",
        ms(t),
        newest.items.len()
    );
    let t = Instant::now();
    let json = serde_json::to_string(&newest).unwrap();
    println!(
        "PERF session_open 5k serialize: {:.1} ms ({} KiB)",
        ms(t),
        json.len() / 1024
    );
    let t = Instant::now();
    let page = core.sessions.transcript_page(&s.id, None, 200).unwrap();
    println!(
        "PERF transcript_page newest 200: {:.1} ms ({} items)",
        ms(t),
        page.items.len()
    );
}

fn write(root: &Path, rel: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "x").unwrap();
}

#[test]
#[ignore]
fn perf_file_tree_20k() {
    let r = TestRepo::new();
    for i in 0..20_000 {
        write(&r.path, &format!("src/m{:03}/f{i}.rs", i % 200));
    }
    for i in 0..5_000 {
        write(&r.path, &format!("flat/f{i}.txt"));
    }
    // A worktree's files are tracked: git consults the index for each name it is asked about.
    std::fs::write(
        r.path.join(".gitignore"),
        "flat/f1.txt
",
    )
    .unwrap();
    run_git(&r.path, &["add", "-A"]).unwrap();
    run_git(&r.path, &["commit", "-qm", "perf fixture"]).unwrap();
    let t = Instant::now();
    let root = list_dir(&r.path, "").unwrap();
    println!(
        "PERF list_dir root: {:.1} ms ({} entries)",
        ms(t),
        root.len()
    );
    let t = Instant::now();
    let src = list_dir(&r.path, "src").unwrap();
    println!(
        "PERF list_dir src (200 dirs): {:.1} ms ({} entries)",
        ms(t),
        src.len()
    );
    let t = Instant::now();
    let flat = list_dir(&r.path, "flat").unwrap();
    println!(
        "PERF list_dir flat (5k files): {:.1} ms ({} entries)",
        ms(t),
        flat.len()
    );
    let t = Instant::now();
    let found = find_files(&r.path, "f1999").unwrap();
    println!(
        "PERF find_files over 25k files: {:.1} ms ({} matches)",
        ms(t),
        found.paths.len()
    );
}

/// Fills the data folder named by `PERF_SEED_DIR` (a throwaway app's, never the user's) with a folder project holding 500
/// sessions, one of them ("perf-5k") with 5k transcript events, for the real-app timings in PERF.md.
#[test]
#[ignore]
fn perf_seed_app_data() {
    let Ok(dir) = std::env::var("PERF_SEED_DIR") else {
        return;
    };
    let folder = std::env::var("PERF_SEED_FOLDER").expect("PERF_SEED_FOLDER");
    let core = open_core(Path::new(&dir));
    let project = core
        .projects
        .add(AddProjectInput {
            path: folder,
            mode: AddMode::Folder,
        })
        .unwrap()
        .remove(0)
        .id;
    for i in 0..499 {
        core.sessions
            .create(CreateSessionInput {
                project_id: project.clone(),
                name: Some(format!("perf-{i:03}")),
                ..Default::default()
            })
            .unwrap();
    }
    let s = core
        .sessions
        .create(CreateSessionInput {
            project_id: project,
            name: Some("perf-5k".into()),
            ..Default::default()
        })
        .unwrap();
    for i in 0..5000 {
        let text = format!("message {i} {}", "lorem ipsum dolor sit amet ".repeat(8));
        let ev = if i % 2 == 0 {
            AgentEvent::UserMessage {
                text,
                attachments: vec![],
                steered: false,
            }
        } else {
            AgentEvent::AssistantText {
                id: format!("a{i}"),
                text,
            }
        };
        core.sessions.append_event(&s.id, ev).unwrap();
    }
}
