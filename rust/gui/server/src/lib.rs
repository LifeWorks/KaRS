//! The headless backend of the GUI: one [`EngineHandle`] behind HTTP.
//!
//! `POST /api` with a [`kappa_gui_api::Request`] (JSON) answers its
//! [`kappa_gui_api::ApiResult`] (JSON): the messages the egui app sends
//! in process, for scripts, other programs and remote use. It is also
//! what a browser build of the app could talk to until the engine itself
//! compiles to wasm (GUI.md, step 15e). It listens on 127.0.0.1 only: one
//! engine, no authentication.

use kappa_gui_core::EngineHandle;

fn header(k: &str, v: &str) -> Option<tiny_http::Header> {
    tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok()
}

/// Answer the requests of `server` (forever)
pub fn serve(server: &tiny_http::Server, engine: &EngineHandle) {
    for mut rq in server.incoming_requests() {
        let r = match (rq.method(), rq.url()) {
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
            (_, "/api") => rq.respond(tiny_http::Response::from_string("method not allowed").with_status_code(405)),
            _ => rq.respond(tiny_http::Response::from_string("not found").with_status_code(404)),
        };
        if let Err(e) = r {
            eprintln!("kappa-gui-server: {e}");
        }
    }
}
