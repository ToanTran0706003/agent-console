use ac_core::background::{is_background_name, BackgroundService, ServedBackground};
use tauri::http::{Response, StatusCode};
use tauri::Manager;

fn scheme_request<'a>(uri_path: &'a str, method: &str) -> Result<&'a str, StatusCode> {
    if method != "GET" {
        return Err(StatusCode::METHOD_NOT_ALLOWED);
    }
    uri_path
        .strip_prefix('/')
        .filter(|name| is_background_name(name))
        .ok_or(StatusCode::NOT_FOUND)
}

fn validate_request(request: &tauri::http::Request<Vec<u8>>) -> Result<&str, StatusCode> {
    let name = scheme_request(request.uri().path(), request.method().as_str())?;
    // wry 0.57.2 reverts Windows' http://acbg.localhost to acbg://localhost.
    if request.uri().host() != Some("localhost") {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(name)
}

fn scheme_response(served: Result<ServedBackground, StatusCode>) -> Response<Vec<u8>> {
    match served {
        Ok(served) => Response::builder()
            .header("Content-Type", served.mime)
            .header("Content-Length", served.bytes.len())
            .header("X-Content-Type-Options", "nosniff")
            .header("Access-Control-Allow-Origin", "*")
            .header("Cache-Control", "private, max-age=31536000, immutable")
            .body(served.bytes)
            .expect("fixed background headers"),
        Err(status) => Response::builder()
            .status(status)
            .body(Vec::new())
            .expect("empty background error response"),
    }
}

fn serving_response(
    serve: impl FnOnce() -> Result<ServedBackground, StatusCode>,
) -> Response<Vec<u8>> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| scheme_response(serve())))
        .unwrap_or_else(|_| scheme_response(Err(StatusCode::INTERNAL_SERVER_ERROR)))
}

fn serve_request(
    service: Option<&BackgroundService>,
    uri_path: &str,
    method: &str,
) -> Result<ServedBackground, StatusCode> {
    let name = scheme_request(uri_path, method)?;
    // The core checks CURRENT settings under its lock and joins only the stored file name.
    service
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?
        .serve(name)
        .map_err(|_| StatusCode::NOT_FOUND)
}

pub fn handle<R: tauri::Runtime>(
    context: tauri::UriSchemeContext<'_, R>,
    request: tauri::http::Request<Vec<u8>>,
    responder: tauri::UriSchemeResponder,
) {
    if let Err(status) = validate_request(&request) {
        responder.respond(scheme_response(Err(status)));
        return;
    }
    // setup manages AppState only on success; StartupError (or not-yet-ready) is 503.
    let core = context
        .app_handle()
        .try_state::<crate::state::AppState>()
        .map(|state| state.core.clone());
    tauri::async_runtime::spawn_blocking(move || {
        let response = serving_response(|| {
            let service = core
                .map(|core| BackgroundService::new(core.data_dir.clone(), core.settings.clone()));
            serve_request(
                service.as_ref(),
                request.uri().path(),
                request.method().as_str(),
            )
        });
        responder.respond(response);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use ac_core::background::ServedBackground;
    use tauri::http::StatusCode;

    const CURRENT: &str = "bg-01234567-89ab-cdef-0123-456789abcdef.png";

    // S-BG-2: a panicking serving operation must complete with an empty 500.
    #[test]
    fn background_serving_panic_returns_empty_500() {
        let response = serving_response(|| panic!("injected serving panic"));
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(response.body().is_empty());
    }

    // S-BG-2: wry 0.57.2 reverts http://acbg.localhost to acbg://localhost.
    #[test]
    fn background_request_pins_localhost() {
        for host in [
            "evil.example",
            "acbg.localhost",
            "localhost.evil",
            "127.0.0.1",
        ] {
            let request = tauri::http::Request::builder()
                .uri(format!("acbg://{host}/{CURRENT}"))
                .body(Vec::new())
                .unwrap();
            assert_eq!(validate_request(&request), Err(StatusCode::NOT_FOUND));
        }
        let request = tauri::http::Request::builder()
            .uri(format!("acbg://localhost/{CURRENT}"))
            .body(Vec::new())
            .unwrap();
        assert_eq!(validate_request(&request), Ok(CURRENT));
    }

    // S-BG-2: each supported extension has exactly the five scheme headers.
    #[test]
    fn background_response_has_safe_headers_for_each_extension() {
        for mime in [
            "image/png",
            "image/jpeg",
            "image/gif",
            "image/webp",
            "image/avif",
        ] {
            let response = scheme_response(Ok(ServedBackground {
                bytes: vec![1, 2, 3],
                mime,
            }));
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers().len(), 5);
            for (header, value) in [
                ("content-type", mime),
                ("content-length", "3"),
                ("x-content-type-options", "nosniff"),
                ("access-control-allow-origin", "*"),
                ("cache-control", "private, max-age=31536000, immutable"),
            ] {
                assert_eq!(response.headers()[header], value);
            }
            assert_eq!(response.body(), &[1, 2, 3]);
        }
    }

    // S-BG-2: reject the BG-R2 traversal list before filesystem access.
    #[test]
    fn background_request_rejects_traversal() {
        for name in [
            "../a".to_string(),
            "..\\a".into(),
            "%2e%2e%2fa".into(),
            format!("{CURRENT}."),
            format!("{CURRENT}:x"),
            CURRENT.to_uppercase(),
            "C:\\private\\wallpaper.png".into(),
            String::new(),
            format!("/{CURRENT}"),
            format!("{CURRENT} "),
        ] {
            assert_eq!(
                scheme_request(&format!("/{name}"), "GET"),
                Err(StatusCode::NOT_FOUND)
            );
        }
        assert_eq!(scheme_request(&format!("/{CURRENT}"), "GET"), Ok(CURRENT));
    }

    // S-BG-2: HEAD and POST never return wallpaper bytes, even for a valid name.
    #[test]
    fn background_request_allows_get_only() {
        for method in ["HEAD", "POST", "PUT", "DELETE", "OPTIONS", "get"] {
            assert_eq!(
                scheme_request(&format!("/{CURRENT}"), method),
                Err(StatusCode::METHOD_NOT_ALLOWED)
            );
        }
    }

    // S-BG-2: errors (including startup failure) disclose no filesystem path or detail.
    #[test]
    fn background_error_responses_have_empty_bodies() {
        for status in [
            StatusCode::NOT_FOUND,
            StatusCode::METHOD_NOT_ALLOWED,
            StatusCode::SERVICE_UNAVAILABLE,
        ] {
            let response = scheme_response(Err(status));
            assert_eq!(response.status(), status);
            assert!(response.body().is_empty());
        }
    }

    struct TestDir(std::path::PathBuf);
    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // S-BG-2: even a correctly shaped stale or foreign name cannot read a file.
    #[test]
    fn background_serves_only_current_file_and_fails_closed_without_state() {
        use ac_core::{
            background::BackgroundService, db::Db, events::RecordingSink, settings::SettingsService,
        };
        use std::sync::Arc;
        let dir = TestDir(std::env::temp_dir().join(ac_core::ids::new_id()));
        std::fs::create_dir(&dir.0).unwrap();
        let settings = Arc::new(SettingsService::new(
            Arc::new(Db::open_in_memory().unwrap()),
            RecordingSink::new(),
        ));
        let service = BackgroundService::new(dir.0.clone(), settings);
        let source = dir.0.join("private-source.gif");
        // One complete 1x1 GIF, including a frame and trailer.
        let bytes = b"GIF89a\x01\0\x01\0\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x01\0\0\x3b";
        std::fs::write(&source, bytes).unwrap();
        let old = service.import(&source).unwrap().background.file;
        let current = service.import(&source).unwrap().background.file;
        // Keep unauthorized files present: a missing file must not mask a missing CURRENT check.
        for name in [old.as_str(), CURRENT] {
            std::fs::write(
                dir.0.join("background").join(name),
                b"private old wallpaper",
            )
            .unwrap();
        }
        for name in [
            old,
            CURRENT.into(),
            "../a".into(),
            "..\\a".into(),
            "%2e%2e%2fa".into(),
            format!("{current}."),
            format!("{current}:x"),
            current.to_uppercase(),
            source.to_string_lossy().into_owned(),
            String::new(),
        ] {
            let response =
                scheme_response(serve_request(Some(&service), &format!("/{name}"), "GET"));
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
            assert!(response.body().is_empty());
        }
        let response =
            scheme_response(serve_request(Some(&service), &format!("/{current}"), "GET"));
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["content-type"], "image/gif");
        assert_eq!(response.body(), bytes);
        for method in ["HEAD", "POST"] {
            let response = scheme_response(serve_request(
                Some(&service),
                &format!("/{current}"),
                method,
            ));
            assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
            assert!(response.body().is_empty());
        }
        let response = scheme_response(serve_request(None, &format!("/{current}"), "GET"));
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(response.body().is_empty());
        service.clear().unwrap();
        assert_eq!(
            serve_request(Some(&service), &format!("/{current}"), "GET").unwrap_err(),
            StatusCode::NOT_FOUND
        );
    }
}
