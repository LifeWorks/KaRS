//! `kappa-gui-server [--port N] [--bind ADDRESS]`: the GUI's engine API
//! (`POST /api`, JSON requests of kappa-gui-api) at
//! http://ADDRESS:N/api (default 127.0.0.1:8080). The app's remote engine
//! (Project > Engine…, "Remote server") talks to it. There is no
//! authentication: bind another address than 127.0.0.1 only on a trusted
//! network (or behind a proxy that authenticates).

fn main() {
    let mut port = 8080u16;
    let mut bind = String::from("127.0.0.1");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match (a.as_str(), args.next()) {
            ("--port", Some(p)) => match p.parse() {
                Ok(p) => port = p,
                Err(e) => return eprintln!("kappa-gui-server: --port {p}: {e}"),
            },
            ("--bind", Some(b)) => bind = b,
            _ => return eprintln!("usage: kappa-gui-server [--port N] [--bind ADDRESS]"),
        }
    }
    let engine = match kappa_gui_core::EngineHandle::spawn() {
        Ok(e) => e,
        Err(e) => return eprintln!("kappa-gui-server: engine thread: {e}"),
    };
    let server = match tiny_http::Server::http((bind.as_str(), port)) {
        Ok(s) => s,
        Err(e) => return eprintln!("kappa-gui-server: {bind}:{port}: {e}"),
    };
    if bind != "127.0.0.1" && bind != "localhost" && bind != "::1" {
        eprintln!("kappa-gui-server: listening on {bind}: anyone who reaches it can use the engine (no authentication)");
    }
    // the port given, or the one chosen for --port 0
    let addr = server.server_addr().to_ip().map_or_else(|| format!("{bind}:{port}"), |a| a.to_string());
    println!("kappa-gui-server: http://{addr}/api");
    kappa_gui_server::serve(&server, &engine);
}
