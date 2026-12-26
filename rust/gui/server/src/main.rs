//! `kappa-gui-server [--port N] [--dist DIR]`: the GUI in a browser at
//! http://127.0.0.1:N/ (default 8080; DIR: the front end built by trunk,
//! default `frontend/dist` of the GUI workspace)

use std::path::PathBuf;

fn main() {
    let mut port = 8080u16;
    let mut dist = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../frontend/dist"));
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match (a.as_str(), args.next()) {
            ("--port", Some(p)) => match p.parse() {
                Ok(p) => port = p,
                Err(e) => return eprintln!("kappa-gui-server: --port {p}: {e}"),
            },
            ("--dist", Some(d)) => dist = PathBuf::from(d),
            _ => return eprintln!("usage: kappa-gui-server [--port N] [--dist DIR]"),
        }
    }
    let engine = match kappa_gui_core::EngineHandle::spawn() {
        Ok(e) => e,
        Err(e) => return eprintln!("kappa-gui-server: engine thread: {e}"),
    };
    let server = match tiny_http::Server::http(("127.0.0.1", port)) {
        Ok(s) => s,
        Err(e) => return eprintln!("kappa-gui-server: 127.0.0.1:{port}: {e}"),
    };
    println!("kappa-gui-server: http://127.0.0.1:{port}/ (front end: {})", dist.display());
    kappa_gui_server::serve(&server, &engine, Some(&dist));
}
