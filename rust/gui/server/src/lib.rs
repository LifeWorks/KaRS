//! The headless backend of the GUI: one [`EngineHandle`] behind HTTP.
//!
//! - `POST /api` with a [`kappa_gui_api::Request`] (JSON) answers its
//!   [`kappa_gui_api::ApiResult`] (JSON): the same messages as the Tauri
//!   shell's `kappa` command;
//! - `GET /...` serves the built front end (`trunk build` output).
//!
//! It is the browser build of the GUI until the engine compiles to wasm
//! (GUI.md), and what the Playwright tests drive. It listens on
//! 127.0.0.1 only: one engine, no authentication.

use kappa_gui_core::EngineHandle;
use std::path::{Component, Path, PathBuf};

fn content_type(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
}

/// The file of `url` under `root` (`/` is `index.html`); `None` for a path
/// that leaves `root`
fn static_path(root: &Path, url: &str) -> Option<PathBuf> {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let rel = Path::new(path.trim_start_matches('/'));
    if rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return None;
    }
    let p = root.join(rel);
    Some(if p.is_dir() { p.join("index.html") } else { p })
}

fn header(k: &str, v: &str) -> Option<tiny_http::Header> {
    tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok()
}

/// Answer the requests of `server` (forever)
pub fn serve(server: &tiny_http::Server, engine: &EngineHandle, root: Option<&Path>) {
    for mut rq in server.incoming_requests() {
        let url = rq.url().to_string();
        let r = match (rq.method(), url.as_str()) {
            (tiny_http::Method::Post, "/api") => {
                let mut body = String::new();
                let resp = match rq.as_reader().read_to_string(&mut body) {
                    Ok(_) => tiny_http::Response::from_string(engine.call_json(&body)),
                    Err(e) => tiny_http::Response::from_string(e.to_string()).with_status_code(400),
                };
                rq.respond(match header("Content-Type", "application/json") {
                    Some(h) => resp.with_header(h),
                    None => resp,
                })
            }
            (tiny_http::Method::Get, _) => match root.and_then(|r| static_path(r, &url)) {
                Some(p) => match std::fs::File::open(&p) {
                    Ok(f) => {
                        let resp = tiny_http::Response::from_file(f);
                        rq.respond(match header("Content-Type", content_type(&p)) {
                            Some(h) => resp.with_header(h),
                            None => resp,
                        })
                    }
                    Err(_) => rq.respond(tiny_http::Response::from_string("not found").with_status_code(404)),
                },
                None => rq.respond(tiny_http::Response::from_string("not found").with_status_code(404)),
            },
            _ => rq.respond(tiny_http::Response::from_string("method not allowed").with_status_code(405)),
        };
        if let Err(e) = r {
            eprintln!("kappa-gui-server: {e}");
        }
    }
}
