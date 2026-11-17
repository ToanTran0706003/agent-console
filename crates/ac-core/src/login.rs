//! Signing in to an agent CLI (S-AC-7): the CLI's own login command, run in a terminal of its own with the login folder
//! of the account in its environment. The app only hosts the terminal. It sees no password, no code and no token: the
//! person types into the CLI, which talks to the provider, and afterwards the app asks `auth::check` who is logged in.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    accounts::config_env,
    events::{CoreEvent, EventSink},
    ids::new_id,
    model::Provider,
    proc::cli_argv,
    pty::{PtyHooks, PtyManager, PtySpec},
    settings::SettingsService,
    CoreError, Result,
};

/// The program and arguments of the CLI's own sign-in: `claude auth login`, `codex login`.
pub fn login_command(provider: Provider, program: Option<&str>) -> (String, Vec<String>) {
    match provider {
        Provider::Claude => cli_argv(program.unwrap_or("claude"), &["auth", "login"]),
        Provider::Codex => cli_argv(program.unwrap_or("codex"), &["login"]),
    }
}

fn key(id: &str) -> String {
    format!("login:{id}")
}

pub struct LoginService {
    // ponytail: an ended login keeps its (capped) backlog in the PTY table until the app exits; a handful per run.
    pty: Arc<PtyManager>,
    settings: Arc<SettingsService>,
    sink: Arc<dyn EventSink>,
    cwd: PathBuf,
}

impl LoginService {
    pub fn new(
        pty: Arc<PtyManager>,
        settings: Arc<SettingsService>,
        sink: Arc<dyn EventSink>,
        cwd: PathBuf,
    ) -> Self {
        Self {
            pty,
            settings,
            sink,
            cwd,
        }
    }

    /// Starts the sign-in of `provider` on `config_dir` (`None`: the CLI's own default folder). `on_data` gets the
    /// terminal output, the backlog first. The answer is the login's id; its end arrives as `login-ended`.
    pub fn open(
        &self,
        provider: Provider,
        config_dir: Option<&str>,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        // Codex refuses a CODEX_HOME that does not exist, and Claude would quietly make one: say it here, in words.
        if config_dir.is_some_and(|dir| !Path::new(dir).is_dir()) {
            return Err(CoreError::Invalid("the login folder does not exist".into()));
        }
        let settings = self.settings.get()?;
        let configured = match provider {
            Provider::Claude => settings.claude_path,
            Provider::Codex => settings.codex_path,
        };
        let (program, args) = login_command(provider, configured.as_deref());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        self.open_command(
            &program,
            &args,
            config_env(provider, config_dir),
            cols,
            rows,
            on_data,
        )
    }

    pub fn open_command(
        &self,
        program: &str,
        args: &[&str],
        env: Vec<(String, String)>,
        cols: u16,
        rows: u16,
        on_data: Box<dyn Fn(String) + Send>,
    ) -> Result<String> {
        let id = new_id();
        let (sink, ended) = (self.sink.clone(), id.clone());
        self.pty.open(
            &key(&id),
            PtySpec {
                program: program.into(),
                args: args.iter().map(|a| (*a).to_owned()).collect(),
                cwd: self.cwd.clone(),
                env,
                cols,
                rows,
            },
            PtyHooks {
                on_bytes: Box::new(|_| {}),
                on_exit: Box::new(move |code| {
                    sink.emit(CoreEvent::LoginEnded {
                        login_id: ended,
                        code,
                    })
                }),
            },
        )?;
        self.pty.watch(&key(&id), on_data)?;
        Ok(id)
    }

    pub fn write(&self, id: &str, data: &str) -> Result<()> {
        self.pty.write(&key(id), data)
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        self.pty.resize(&key(id), cols, rows)
    }

    /// Cancels a login that still runs (the whole tree: `cmd.exe` is not the CLI); one that is over is left alone.
    pub fn close(&self, id: &str) -> Result<()> {
        self.pty.kill(&key(id))
    }
}
