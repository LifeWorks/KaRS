//! The headless backend of the GUI: one [`EngineHandle`] behind HTTP.
//!
//! `POST /api` with a [`kappa_gui_api::Request`] (JSON) answers its
//! [`kappa_gui_api::ApiResult`] (JSON): the messages the egui app sends
//! in process, for scripts, other programs and the app's remote engine
//! (step 15f: a project's engine "remote server", `kappa_gui_core::
//! remote::Http`). The answers allow any origin (CORS: `Access-Control-
//! Allow-Origin: *`, and the preflight `OPTIONS /api` is answered), so the
//! browser build of the app, served from elsewhere, can use it too. One
//! engine, no authentication: it listens on 127.0.0.1 unless told
//! otherwise (`--bind`).

use kappa_gui_core::EngineHandle;

fn header(k: &str, v: &str) -> Option<tiny_http::Header> {
    tiny_http::Header::from_bytes(k.as_bytes(), v.as_bytes()).ok()
}

/// The CORS headers of every answer
fn cors<R: std::io::Read>(mut resp: tiny_http::Response<R>) -> tiny_http::Response<R> {
    for (k, v) in [
        ("Access-Control-Allow-Origin", "*"),
        ("Access-Control-Allow-Methods", "POST, OPTIONS"),
        ("Access-Control-Allow-Headers", "Content-Type"),
        ("Access-Control-Max-Age", "86400"),
    ] {
        if let Some(h) = header(k, v) {
            resp.add_header(h);
        }
    }
    resp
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
                rq.respond(cors(match header("Content-Type", "application/json") {
                    Some(h) => resp.with_header(h),
                    None => resp,
                }))
            }
            (tiny_http::Method::Options, "/api") => rq.respond(cors(tiny_http::Response::empty(204))),
            (_, "/api") => rq.respond(cors(tiny_http::Response::from_string("method not allowed").with_status_code(405))),
            _ => rq.respond(tiny_http::Response::from_string("not found").with_status_code(404)),
        };
        if let Err(e) = r {
            eprintln!("kappa-gui-server: {e}");
        }
    }
}
