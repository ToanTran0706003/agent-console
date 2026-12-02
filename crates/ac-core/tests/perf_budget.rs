//! Performance budget probes (docs/reviews/PERF.md). Ignored by default: run with
//! `cargo test -p ac-core --release --test perf_budget -- --ignored --nocapture --test-threads=1`.
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ac_core::agents::event::AgentEvent;
use ac_core::events::RecordingSink;
use ac_core::files::{find_files, list_dir};
use ac_core::git::run_git;
use ac_core::model::{AddMode, AddProjectInput, CreateSessionInput, SettingsPatch};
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

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// p50, p95 and max of a sample in ms (nearest rank), and its size.
fn spread(mut v: Vec<f64>) -> (f64, f64, f64, usize) {
    v.sort_by(|a, b| a.total_cmp(b));
    let rank = |q: f64| v[((q * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1];
    (rank(0.50), rank(0.95), *v.last().unwrap(), v.len())
}

/// What the two IPC commands do in the core, each on its own thread every 250 ms: the soak calls both at once.
fn probe_reads(core: &Core, run: Duration) -> (Vec<f64>, Vec<f64>) {
    let end = Instant::now() + run;
    std::thread::scope(|scope| {
        let settings = scope.spawn(|| {
            let mut out = vec![];
            while Instant::now() < end {
                let t = Instant::now();
                let s = core.settings.get().unwrap();
                let _ = serde_json::to_string(&s).unwrap();
                out.push(ms(t));
                std::thread::sleep(Duration::from_millis(250));
            }
            out
        });
        let list = scope.spawn(|| {
            let mut out = vec![];
            while Instant::now() < end {
                let t = Instant::now();
                let l = core.sessions.list().unwrap();
                let _ = serde_json::to_string(&l).unwrap();
                out.push(ms(t));
                std::thread::sleep(Duration::from_millis(250));
            }
            out
        });
        (settings.join().unwrap(), list.join().unwrap())
    })
}

/// S-RS-11 (M24-T02b, M-R1): `settings_get` and `sessions_list` timed in the core alone while ten sessions append
/// events, as under the freeze load. No window and no WebView: whatever the soak's p95 has beyond this is the app's
/// main thread or the window. Env: PERF_RATE = events a second in total (0 = unpaced; default 500), PERF_SECONDS
/// (default 60). Run with `--release --test perf_budget -- --ignored --nocapture --test-threads=1`.
#[test]
#[ignore]
fn perf_reads_under_append_load() {
    let (_d, _f, core, project) = folder_core();
    // Every settings block stored once, as after a user changed each: the decode cost grows with the stored keys.
    let all = serde_json::to_value(core.settings.get().unwrap()).unwrap();
    let mut stored = 0;
    for (key, value) in all.as_object().unwrap() {
        let mut one = serde_json::Map::new();
        one.insert(key.clone(), value.clone());
        let one = serde_json::Value::Object(one);
        if let Ok(patch) = serde_json::from_value::<SettingsPatch>(one) {
            if patch != SettingsPatch::default() && core.settings.set(patch).is_ok() {
                stored += 1;
            }
        }
    }
    let mut busy = vec![];
    for i in 0..500 {
        let s = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.clone(),
                name: Some(format!("s{i}")),
                ..Default::default()
            })
            .unwrap();
        if i < 10 {
            busy.push(s.id);
        }
    }
    let rate = env_u64("PERF_RATE", 500);
    let seconds = env_u64("PERF_SECONDS", 60);

    let (floor_settings, floor_list) = probe_reads(&core, Duration::from_secs(5));

    let stop = AtomicBool::new(false);
    let appended = AtomicU64::new(0);
    let longest = Mutex::new(0f64);
    let started = Instant::now();
    let appenders = busy.len() as f64;
    let (load_settings, load_list) = std::thread::scope(|scope| {
        for id in &busy {
            let (stop, appended, longest, core) = (&stop, &appended, &longest, &core);
            scope.spawn(move || {
                // Each session takes its share of the rate; deadlines, so a slow append is not paid twice.
                let gap = (rate > 0).then(|| Duration::from_secs_f64(appenders / rate as f64));
                let mut next = Instant::now();
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    let ev = match n % 3 {
                        0 => AgentEvent::ToolStarted {
                            id: format!("t{n}"),
                            name: "Read".into(),
                            input: serde_json::json!({ "file_path": "src/lib.rs" }),
                        },
                        1 => AgentEvent::ToolFinished {
                            id: format!("t{}", n - 1),
                            ok: true,
                            output_preview: "line ".repeat(40),
                        },
                        _ => AgentEvent::AssistantText {
                            id: format!("a{n}"),
                            text: "lorem ipsum dolor sit amet ".repeat(8),
                        },
                    };
                    let t = Instant::now();
                    core.sessions.append_event(id, ev).unwrap();
                    let took = ms(t);
                    {
                        let mut worst = longest.lock().unwrap();
                        if took > *worst {
                            *worst = took;
                        }
                    }
                    appended.fetch_add(1, Ordering::Relaxed);
                    n += 1;
                    if let Some(gap) = gap {
                        next += gap;
                        if let Some(wait) = next.checked_duration_since(Instant::now()) {
                            std::thread::sleep(wait);
                        }
                    }
                }
            });
        }
        let r = probe_reads(&core, Duration::from_secs(seconds));
        stop.store(true, Ordering::Relaxed);
        r
    });
    let reached = appended.load(Ordering::Relaxed) as f64 / started.elapsed().as_secs_f64();

    println!("PERF M-R1 settings blocks stored: {stored}");
    for (label, v) in [
        ("floor settings_get", floor_settings),
        ("floor sessions_list", floor_list),
        ("load settings_get", load_settings),
        ("load sessions_list", load_list),
    ] {
        let (p50, p95, max, n) = spread(v);
        println!("PERF M-R1 {label}: p50 {p50:.1} ms, p95 {p95:.1} ms, max {max:.1} ms (n {n})");
    }
    println!(
        "PERF M-R1 appends: asked {rate}/s, reached {reached:.0}/s, longest {:.1} ms",
        *longest.lock().unwrap()
    );
}
