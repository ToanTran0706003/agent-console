// S-SE-12
use std::path::Path;

use ac_core::{
    events::RecordingSink,
    git::run_git,
    model::*,
    sessions::runtime::NoopRuntime,
    testing::{temp_dir, TestDir, TestRepo},
    Core,
};
use serde_json::json;

fn setup() -> (TestDir, TestRepo, Core, Session) {
    let data = temp_dir();
    let core = Core::open_with_runtime(
        data.path(),
        RecordingSink::new(),
        std::sync::Arc::new(NoopRuntime),
    )
    .unwrap();
    let repo = TestRepo::new();
    let project = core
        .projects
        .add(AddProjectInput {
            path: repo.path.to_string_lossy().into(),
            mode: AddMode::Repo,
        })
        .unwrap()
        .remove(0);
    let session = core
        .sessions
        .create(CreateSessionInput {
            project_id: project.id,
            agent: AgentKind::Blank,
            mode: SessionMode::Chat,
            ..Default::default()
        })
        .unwrap();
    (data, repo, core, session)
}

fn patch(core: &Core, block: serde_json::Value) {
    core.settings
        .set(serde_json::from_value(json!({"source_control": block})).unwrap())
        .unwrap();
}

// S-SE-12
#[test]
fn g1_block_defaults_and_validation() {
    let (_data, _repo, core, _) = setup();
    let value = serde_json::to_value(core.settings.get().unwrap().source_control).unwrap();
    assert_eq!(
        value,
        json!({
            "group_order":"changes_first", "compare_base":"repository_default",
            "auto_rename_branch":true, "auto_name_session":true, "ai_enabled":true,
            "recipes":{
                "commit_message":{"agent":"none", "args":"", "template":"{basePrompt}"},
                "branch_name":{"agent":"none", "args":"", "template":"{basePrompt}"}
            },
            "custom_command":"", "ledger_model":"haiku"
        })
    );
    for field in ["template", "args"] {
        let limit = if field == "template" { 8000 } else { 2000 };
        for recipe in ["commit_message", "branch_name"] {
            patch(&core, json!({"recipes":{recipe:{field:"ế".repeat(limit)}}}));
            let before = core.settings.get().unwrap();
            let invalid: SettingsPatch = serde_json::from_value(
                json!({"source_control":{"recipes":{recipe:{field:"ế".repeat(limit + 1)}}}}),
            )
            .unwrap();
            assert!(core.settings.set(invalid).is_err(), "{recipe}.{field}");
            assert_eq!(core.settings.get().unwrap(), before);
        }
    }
    patch(&core, json!({"custom_command":"ế".repeat(2000)}));
    let before = core.settings.get().unwrap();
    let invalid: SettingsPatch = serde_json::from_value(json!({
        "source_control":{"custom_command":"ế".repeat(2001)}
    }))
    .unwrap();
    assert!(
        core.settings.set(invalid).is_err(),
        "custom_command over 2000 characters"
    );
    assert_eq!(core.settings.get().unwrap(), before);
}

// S-SE-12
#[test]
fn g1_rename_once_persists_and_keeps_live_worktree_path() {
    let (data, _repo, core, s) = setup();
    core.sessions
        .rename_from_first_message(&s.id, "Sửa lỗi Đơn hàng #42!")
        .unwrap();
    let renamed = core.sessions.get(&s.id).unwrap();
    assert_eq!(renamed.title, "Sửa lỗi Đơn hàng");
    assert_eq!(
        renamed.worktree.as_ref().unwrap().branch,
        "test-user/sua-loi-don-hang-42"
    );
    assert_eq!(renamed.cwd, s.cwd);
    assert_eq!(
        run_git(Path::new(&s.cwd), &["branch", "--show-current"])
            .unwrap()
            .trim(),
        "test-user/sua-loi-don-hang-42"
    );
    drop(core);
    let reopened = Core::open_with_runtime(
        data.path(),
        RecordingSink::new(),
        std::sync::Arc::new(NoopRuntime),
    )
    .unwrap();
    reopened
        .sessions
        .rename_from_first_message(&s.id, "another task")
        .unwrap();
    assert_eq!(
        reopened.sessions.get(&s.id).unwrap().worktree,
        renamed.worktree
    );
}

// S-SE-12
#[test]
fn g1_manual_branch_rename_wins_even_if_renamed_back() {
    for back in [false, true] {
        let (_data, _repo, core, s) = setup();
        let cwd = Path::new(&s.cwd);
        run_git(cwd, &["branch", "-m", "manual-name"]).unwrap();
        if back {
            run_git(cwd, &["branch", "-m", &s.worktree.as_ref().unwrap().branch]).unwrap();
        }
        let branch = run_git(cwd, &["branch", "--show-current"]).unwrap();
        core.sessions
            .rename_from_first_message(&s.id, "fix bug")
            .unwrap();
        assert_eq!(run_git(cwd, &["branch", "--show-current"]).unwrap(), branch);
        core.sessions
            .rename_from_first_message(&s.id, "second task")
            .unwrap();
        assert_eq!(run_git(cwd, &["branch", "--show-current"]).unwrap(), branch);
    }
}

// S-SE-12
#[test]
fn g1_never_rename_upstream_or_pushed_branch() {
    for upstream in [false, true] {
        let (_data, _repo, core, s) = setup();
        let cwd = Path::new(&s.cwd);
        let branch = &s.worktree.as_ref().unwrap().branch;
        run_git(
            cwd,
            &[
                "update-ref",
                &format!("refs/remotes/origin/{branch}"),
                "HEAD",
            ],
        )
        .unwrap();
        if upstream {
            run_git(
                cwd,
                &["config", &format!("branch.{branch}.remote"), "origin"],
            )
            .unwrap();
            run_git(
                cwd,
                &[
                    "config",
                    &format!("branch.{branch}.merge"),
                    &format!("refs/heads/{branch}"),
                ],
            )
            .unwrap();
        }
        core.sessions
            .rename_from_first_message(&s.id, "fix pushed branch")
            .unwrap();
        assert_eq!(
            run_git(cwd, &["branch", "--show-current"]).unwrap().trim(),
            branch
        );
        run_git(
            cwd,
            &["update-ref", "-d", &format!("refs/remotes/origin/{branch}")],
        )
        .unwrap();
        core.sessions
            .rename_from_first_message(&s.id, "try again")
            .unwrap();
        assert_eq!(
            run_git(cwd, &["branch", "--show-current"]).unwrap().trim(),
            branch
        );
    }
}

// S-SE-12: pushing without -u to a differently named remote ref is still a push.
#[test]
fn g1_never_rename_after_push_to_a_different_remote_name() {
    let (_data, _repo, core, s) = setup();
    let cwd = Path::new(&s.cwd);
    // The sandbox cannot start Git's receive-pack shell. Reproduce the local
    // tracking ref and reflog that a successful push writes, without a transport.
    run_git(
        cwd,
        &[
            "update-ref",
            "--create-reflog",
            "-m",
            "update by push",
            "refs/remotes/origin/published-task",
            "HEAD",
        ],
    )
    .unwrap();
    assert!(ac_core::git::status::status(cwd)
        .unwrap()
        .upstream
        .is_none());
    core.sessions
        .rename_from_first_message(&s.id, "fix published task")
        .unwrap();
    assert_eq!(
        run_git(cwd, &["branch", "--show-current"]).unwrap().trim(),
        s.worktree.unwrap().branch
    );
}

// S-SE-12
#[test]
fn g1_name_and_branch_switches_are_independent() {
    let (_data, _repo, core, s) = setup();
    patch(&core, json!({"auto_name_session":false}));
    core.sessions
        .rename_from_first_message(&s.id, "fix this bug now please")
        .unwrap();
    let got = core.sessions.get(&s.id).unwrap();
    assert_eq!(got.title, s.title);
    assert_eq!(
        got.worktree.unwrap().branch,
        "test-user/fix-this-bug-now-please"
    );
    patch(&core, json!({}));
    core.sessions
        .rename_from_first_message(&s.id, "later title must not win")
        .unwrap();
    assert_eq!(core.sessions.get(&s.id).unwrap().title, s.title);

    let (_data, _repo, core, s) = setup();
    patch(&core, json!({"auto_rename_branch":false}));
    core.sessions
        .rename_from_first_message(&s.id, "fix this bug now please")
        .unwrap();
    let got = core.sessions.get(&s.id).unwrap();
    assert_eq!(got.title, "fix this bug now");
    assert_eq!(got.worktree, s.worktree);
}

// S-SE-12
#[test]
fn g1_template_render_table_and_utf8_patch_limit() {
    use ac_core::commit_message::{build_commit_prompt, render_template, PATCH_LIMIT};
    for (template, expected) in [
        ("{basePrompt}", "base {branch}"),
        ("{branch}/{branch}", "topic/topic"),
        ("{firstPrompt}|{assistantMessage}", "request|"),
        ("{unknown} {} plain", "{unknown} {} plain"),
        ("{stagedFiles}:{stagedPatch}", "file.rs:+change"),
    ] {
        assert_eq!(
            render_template(
                template,
                &[
                    ("basePrompt", "base {branch}"),
                    ("branch", "topic"),
                    ("firstPrompt", "request"),
                    ("assistantMessage", ""),
                    ("stagedFiles", "file.rs"),
                    ("stagedPatch", "+change"),
                ]
            ),
            expected
        );
    }
    let patch = "ế".repeat(PATCH_LIMIT);
    let prompt = build_commit_prompt("{stagedPatch}", "topic", "file.rs", &patch);
    assert!(prompt.len() <= PATCH_LIMIT);
    assert_eq!(prompt.len(), PATCH_LIMIT / 3 * 3);
    assert_eq!(
        build_commit_prompt("{branch}|{stagedFiles}|{stagedPatch}", "topic", "a", "+x"),
        "topic|a|+x"
    );
}

// S-SE-12
#[test]
fn g1_compare_base_selection_preserves_default_and_staged_diff() {
    use ac_core::git::{
        diff::{diff_file, diff_file_with_base},
        status::compare_base,
    };
    use ac_core::settings_blocks::source_control::CompareBase;
    let repo = TestRepo::new();
    assert_eq!(
        compare_base(&repo.path, CompareBase::RepositoryDefault).unwrap(),
        None
    );
    assert_eq!(
        compare_base(&repo.path, CompareBase::Upstream).unwrap(),
        None
    );
    repo.commit_file("README.md", "committed change\n");
    run_git(&repo.path, &["branch", "--set-upstream-to=develop", "main"]).unwrap();
    assert_eq!(
        compare_base(&repo.path, CompareBase::Upstream)
            .unwrap()
            .as_deref(),
        Some("refs/heads/develop")
    );
    assert_eq!(
        diff_file_with_base(
            &repo.path,
            "README.md",
            false,
            CompareBase::RepositoryDefault
        )
        .unwrap(),
        diff_file(&repo.path, "README.md", false).unwrap()
    );
    assert!(
        diff_file_with_base(&repo.path, "README.md", false, CompareBase::Upstream)
            .unwrap()
            .contains("+committed change")
    );
    std::fs::write(repo.path.join("README.md"), "staged change\n").unwrap();
    run_git(&repo.path, &["add", "README.md"]).unwrap();
    assert_eq!(
        diff_file_with_base(&repo.path, "README.md", true, CompareBase::Upstream).unwrap(),
        diff_file(&repo.path, "README.md", true).unwrap()
    );
    run_git(&repo.path, &["branch", "--unset-upstream"]).unwrap();
    assert_eq!(
        diff_file_with_base(&repo.path, "README.md", false, CompareBase::Upstream).unwrap(),
        diff_file(&repo.path, "README.md", false).unwrap()
    );
}

fn fake_agent(core: &Core, s: &Session, result: serde_json::Value) {
    patch(
        core,
        json!({"recipes":{"commit_message":{"agent":"claude", "args":"--model \"two words\""}, "branch_name":{"agent":"claude"}}}),
    );
    core.settings
        .set(SettingsPatch {
            claude_path: Some(Some(env!("CARGO_BIN_EXE_fake-agent").into())),
            ..Default::default()
        })
        .unwrap();
    std::fs::write(
        Path::new(&s.cwd).join("source-control-response.json"),
        result.to_string(),
    )
    .unwrap();
}

// S-SE-12
#[tokio::test]
async fn g1_suggest_fake_agent_and_failure_does_not_change_index() {
    let (_data, _repo, core, s) = setup();
    let cwd = Path::new(&s.cwd);
    std::fs::write(cwd.join("new file.txt"), "staged content\n").unwrap();
    run_git(cwd, &["add", "--", "new file.txt"]).unwrap();
    let before = run_git(cwd, &["diff", "--cached"]).unwrap();
    fake_agent(&core, &s, json!({"result":"feat: staged change\n\nbody"}));
    assert_eq!(
        core.commit_message_suggest(&s.id).await.unwrap(),
        "feat: staged change\n\nbody"
    );
    let prompt = std::fs::read_to_string(cwd.join("source-control-prompt.txt")).unwrap();
    assert!(prompt.contains("new file.txt"));
    assert!(prompt.contains("+staged content"));
    let args: Vec<String> = serde_json::from_str(
        &std::fs::read_to_string(cwd.join("source-control-args.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        args,
        ["--model", "two words", "-p", "--output-format", "json"]
    );
    patch(&core, json!({}));
    core.settings
        .set(SettingsPatch {
            default_agent: Some(AgentKind::Codex),
            ..Default::default()
        })
        .unwrap();
    assert!(core
        .commit_message_suggest(&s.id)
        .await
        .unwrap_err()
        .to_string()
        .contains("Codex headless"));
    core.settings
        .set(SettingsPatch {
            default_agent: Some(AgentKind::Claude),
            ..Default::default()
        })
        .unwrap();
    assert!(core.commit_message_suggest(&s.id).await.is_ok());
    for result in [
        json!({"is_error":true,"result":"recipe denied"}),
        json!({"result":""}),
        json!({"unexpected":"shape"}),
    ] {
        std::fs::write(cwd.join("source-control-response.json"), result.to_string()).unwrap();
        assert!(core.commit_message_suggest(&s.id).await.is_err());
    }
    assert_eq!(run_git(cwd, &["diff", "--cached"]).unwrap(), before);
    patch(
        &core,
        json!({"recipes":{"commit_message":{"agent":"custom"}}, "custom_command":"must-not-run.exe"}),
    );
    assert!(core
        .commit_message_suggest(&s.id)
        .await
        .unwrap_err()
        .to_string()
        .contains("stored only"));
    patch(
        &core,
        json!({"recipes":{"commit_message":{"agent":"codex"}}}),
    );
    assert!(core
        .commit_message_suggest(&s.id)
        .await
        .unwrap_err()
        .to_string()
        .contains("Codex headless"));
    patch(&core, json!({"ai_enabled":false}));
    assert!(core
        .commit_message_suggest(&s.id)
        .await
        .unwrap_err()
        .to_string()
        .contains("disabled"));
}

// S-SE-12
#[test]
fn g1_branch_recipe_validates_one_segment_and_falls_back() {
    for (output, expected) in [
        ("recipe-name", "recipe-name"),
        ("two\nlines", "fix-this"),
        ("bad..name", "fix-this"),
        ("prefix/name", "fix-this"),
    ] {
        let (_data, _repo, core, s) = setup();
        fake_agent(&core, &s, json!({"result":output}));
        core.sessions
            .rename_from_first_message(&s.id, "fix this")
            .unwrap();
        assert_eq!(
            core.sessions.get(&s.id).unwrap().worktree.unwrap().branch,
            format!("test-user/{expected}")
        );
    }
}

// S-SE-12
#[test]
fn g1_slug_collision_uses_a_free_branch_and_manual_title_wins() {
    let (_data, repo, core, s) = setup();
    repo.branch("test-user/fix-this");
    core.sessions
        .update(
            &s.id,
            SessionPatch {
                title: Some("manual title".into()),
                ..Default::default()
            },
        )
        .unwrap();
    core.sessions
        .rename_from_first_message(&s.id, "fix this")
        .unwrap();
    let got = core.sessions.get(&s.id).unwrap();
    assert_eq!(got.title, "manual title");
    assert_eq!(got.worktree.unwrap().branch, "test-user/fix-this-2");
}

// S-SE-12
#[test]
fn g1_branch_recipe_does_not_expand_git_checkout_expressions() {
    let (_data, _repo, core, s) = setup();
    let cwd = Path::new(&s.cwd);
    run_git(cwd, &["checkout", "-b", "other"]).unwrap();
    run_git(cwd, &["checkout", &s.worktree.as_ref().unwrap().branch]).unwrap();
    fake_agent(&core, &s, json!({"result":"@{-1}"}));
    core.sessions
        .rename_from_first_message(&s.id, "fix this")
        .unwrap();
    assert_eq!(
        core.sessions.get(&s.id).unwrap().worktree.unwrap().branch,
        "test-user/fix-this"
    );
}

// S-SE-12, S-AC-2: the branch-name helper runs on the provider's choice; the session's row (its last launch) is never
// read as one.
#[test]
fn g1_branch_recipe_runs_on_the_choice_not_the_session_account() {
    for session_provider in [Some(Provider::Claude), None, Some(Provider::Codex)] {
        let (data, _repo, core, s) = setup();
        let default_dir = data.path().join("default-config");
        let session_dir = data.path().join("session-config");
        std::fs::create_dir(&default_dir).unwrap();
        std::fs::create_dir(&session_dir).unwrap();
        // the choice is signed in: the launch guard finds its login file by name (S-AC-17); nothing reads it
        std::fs::write(default_dir.join(".credentials.json"), "").unwrap();
        let default = core
            .accounts
            .add(
                Provider::Claude,
                "default",
                Some(default_dir.to_str().unwrap()),
            )
            .unwrap();
        core.accounts.set_default(&default.id).unwrap();
        let account = core
            .accounts
            .add(
                session_provider.unwrap_or(Provider::Claude),
                "session",
                Some(session_dir.to_str().unwrap()),
            )
            .unwrap();
        if session_provider.is_some() {
            core.sessions
                .bind_launch_account(&s.id, Some(&account), false)
                .unwrap();
        }
        fake_agent(&core, &s, json!({"result":"account-name"}));
        core.sessions
            .rename_from_first_message(&s.id, "fix account")
            .unwrap();
        assert_eq!(
            core.sessions.get(&s.id).unwrap().worktree.unwrap().branch,
            "test-user/account-name"
        );
        let seen =
            std::fs::read_to_string(Path::new(&s.cwd).join("source-control-env.txt")).unwrap();
        assert_eq!(
            Path::new(&seen),
            &default_dir,
            "session row on {session_provider:?}"
        );
    }
}

// S-SE-12
#[test]
fn g1_branch_recipe_caps_first_prompt_on_utf8_boundary() {
    for template in ["{basePrompt}", "Task: {firstPrompt}"] {
        let (_data, _repo, core, s) = setup();
        fake_agent(&core, &s, json!({"result":"bounded-name"}));
        patch(
            &core,
            json!({"recipes":{"branch_name":{"agent":"claude", "template":template}}}),
        );
        let text = format!("{}ếend", "x".repeat(4095));
        let text = format!("{text}{}", "ế".repeat(34_000));
        core.sessions
            .rename_from_first_message(&s.id, &text)
            .unwrap();
        let prompt =
            std::fs::read_to_string(Path::new(&s.cwd).join("source-control-prompt.txt")).unwrap();
        assert!(prompt.len() < 5 * 1024, "prompt length: {}", prompt.len());
        assert!(prompt.ends_with(&"x".repeat(4095)));
        assert_eq!(
            core.sessions.get(&s.id).unwrap().worktree.unwrap().branch,
            "test-user/bounded-name"
        );
    }
}

// S-SE-12
#[test]
fn g1_branch_recipe_custom_template_args_and_disabled_ai() {
    for enabled in [true, false] {
        let (_data, _repo, core, s) = setup();
        fake_agent(&core, &s, json!({"result":"recipe-name"}));
        patch(
            &core,
            json!({"ai_enabled":enabled, "recipes":{"branch_name":{
                "agent":"claude", "template":"Task: {firstPrompt}", "args":"--model \"two words\""
            }}}),
        );
        core.sessions
            .rename_from_first_message(&s.id, "fix {basePrompt} bug")
            .unwrap();
        let cwd = Path::new(&s.cwd);
        if enabled {
            assert_eq!(
                std::fs::read_to_string(cwd.join("source-control-prompt.txt")).unwrap(),
                "Task: fix {basePrompt} bug"
            );
            let args: Vec<String> = serde_json::from_str(
                &std::fs::read_to_string(cwd.join("source-control-args.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(
                args,
                ["--model", "two words", "-p", "--output-format", "json"]
            );
        } else {
            assert!(!cwd.join("source-control-prompt.txt").exists());
            assert!(!cwd.join("source-control-args.json").exists());
        }
        assert_eq!(
            core.sessions.get(&s.id).unwrap().worktree.unwrap().branch,
            if enabled {
                "test-user/recipe-name"
            } else {
                "test-user/fix-baseprompt-bug"
            }
        );
    }
}

// S-SE-12
#[test]
fn g1_source_control_defaults_round_trip_and_missing_keys() {
    use ac_core::settings_blocks::source_control::{Recipe, SourceControlSettings};

    let defaults = SourceControlSettings::default();
    let expected = json!({
        "group_order":"changes_first", "compare_base":"repository_default",
        "auto_rename_branch":true, "auto_name_session":true, "ai_enabled":true,
        "recipes":{
            "commit_message":{"agent":"none", "args":"", "template":"{basePrompt}"},
            "branch_name":{"agent":"none", "args":"", "template":"{basePrompt}"}
        },
        "custom_command":"", "ledger_model":"haiku"
    });
    assert_eq!(serde_json::to_value(&defaults).unwrap(), expected);
    for key in expected.as_object().unwrap().keys() {
        let mut missing = expected.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert_eq!(
            serde_json::from_value::<SourceControlSettings>(missing).unwrap(),
            defaults,
            "missing {key}"
        );
    }
    for partial in [
        json!({}),
        json!({"recipes":{}}),
        json!({"recipes":{"branch_name":{}}}),
        json!({"recipes":{"commit_message":{}}}),
    ] {
        assert_eq!(
            serde_json::from_value::<SourceControlSettings>(partial).unwrap(),
            defaults
        );
    }
    let mut stored = serde_json::to_value(Settings::default()).unwrap();
    stored["source_control"] =
        json!({"ai_enabled":false,"recipes":{"branch_name":{"args":"--model small"}}});
    let decoded: Settings = serde_json::from_value(stored).unwrap();
    assert!(!decoded.source_control.ai_enabled);
    assert!(decoded.source_control.auto_rename_branch);
    assert_eq!(
        decoded.source_control.recipes.branch_name.args,
        "--model small"
    );
    assert_eq!(
        decoded.source_control.recipes.branch_name.template,
        "{basePrompt}"
    );
    assert_eq!(
        decoded.source_control.recipes.commit_message,
        Recipe::default()
    );
    assert_eq!(
        serde_json::from_value::<SourceControlSettings>(expected).unwrap(),
        defaults
    );
}
