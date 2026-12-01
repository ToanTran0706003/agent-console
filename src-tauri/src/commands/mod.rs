use ac_core::error::ipc_error;

pub mod accounts;
pub mod agent_switch;
pub mod app;
pub mod auth;
pub mod background;
pub mod cleanup;
pub mod db;
pub mod files;
pub mod git;
pub mod hosts;
pub mod ledger;
pub mod monitor;
pub mod notify;
pub mod ops;
pub mod projects;
pub mod pty;
pub mod sessions;
pub mod system;
pub mod tabs;
pub mod team;
pub mod ubuntu;
pub mod usage;

fn join(error: tauri::Error) -> String {
    error.to_string()
}

/// Runs a core call that touches git or the disk off the async workers.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> ac_core::Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(join)?
        .map_err(|error| ipc_error(&error))
}

#[cfg(test)]
mod tests {
    fn raw_error_conversions(source: &str) -> Vec<usize> {
        source
            .match_indices(".map_err")
            .filter_map(|(offset, call)| {
                let closure = source[offset + call.len()..]
                    .trim_start()
                    .strip_prefix('(')?;
                let closure = closure.trim_start();
                let closure = closure
                    .strip_prefix("move ")
                    .unwrap_or(closure)
                    .trim_start();
                let (parameter, body) = closure.strip_prefix('|')?.split_once('|')?;
                let (binding, ty) = parameter.split_once(':').unwrap_or((parameter, ""));
                if matches!(ty.trim(), "JoinError" | "tokio::task::JoinError") {
                    return None;
                }
                let binding = binding.trim();
                let binding = binding.strip_prefix("mut ").unwrap_or(binding).trim_start();
                let body = body.trim_start().trim_start_matches('{').trim_start();
                let body = body.strip_prefix("return ").unwrap_or(body).trim_start();
                raw_error_display(binding, body)
                    .then(|| source[..offset].bytes().filter(|&b| b == b'\n').count() + 1)
            })
            .collect()
    }

    // This scan checks direct Display conversions. Stringification through the join helper
    // is type-checked by Rust, and domain errors go through ipc_error.
    fn raw_error_display(binding: &str, body: &str) -> bool {
        if body
            .strip_prefix(binding)
            .and_then(|rest| rest.trim_start().strip_prefix('.'))
            .and_then(|rest| rest.trim_start().strip_prefix("to_string"))
            .and_then(|rest| rest.trim_start().strip_prefix('('))
            .is_some_and(|rest| rest.trim_start().starts_with(')'))
        {
            return true;
        }
        let Some((template, args)) = body
            .strip_prefix("format!")
            .and_then(|rest| rest.trim_start().strip_prefix('('))
            .and_then(|rest| rest.trim_start().strip_prefix('"'))
            .and_then(|rest| rest.split_once('"'))
        else {
            return false;
        };
        let Some(field) = template.strip_prefix('{').and_then(|s| s.strip_suffix('}')) else {
            return false;
        };
        let argument = field
            .split_once(':')
            .map_or(field, |(argument, _)| argument);
        argument == binding
            || (matches!(argument, "" | "0")
                && args.trim_start().strip_prefix(',').is_some_and(|args| {
                    args.trim_start()
                        .strip_prefix(binding)
                        .is_some_and(|tail| tail.trim_start().starts_with([')', ',']))
                }))
    }

    // S-GL-13
    #[test]
    fn scans_raw_core_error_conversions() {
        for source in [
            r#"result.map_err(|e| format!("{e}"))"#,
            r#"result.map_err(|e| format!("{}", e))"#,
            "result.map_err(|e: CoreError| e . to_string( ))",
            "result.map_err(|err: ac_core::CoreError| err.to_string())",
            "result.map_err(|join_error| join_error.to_string())",
            "result.map_err(move |failure| { failure.to_string() })",
        ] {
            assert_eq!(raw_error_conversions(source), [1], "{source}");
        }
        for source in [
            "result.map_err(|e: tokio::task::JoinError| e.to_string())",
            "result.map_err(join)",
            "result.map_err(|e| ipc_error(&e))",
        ] {
            assert!(raw_error_conversions(source).is_empty(), "{source}");
        }
    }

    // S-GL-13
    #[test]
    fn core_errors_go_through_ipc_error() {
        let commands = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands");
        let mut raw = Vec::new();
        for entry in std::fs::read_dir(commands).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let production = source.split("#[cfg(test)]").next().unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            raw.extend(
                raw_error_conversions(production)
                    .into_iter()
                    .map(|line| format!("{name}:{line}")),
            );
        }
        raw.sort();
        assert!(
            raw.is_empty(),
            "CoreError bypasses ipc_error at {}",
            raw.join(", ")
        );
    }
}
