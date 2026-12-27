//! The HTTP backend: a project and a simulation through `POST /api`

use std::io::{Read, Write};

fn post(addr: &std::net::SocketAddr, body: &str) -> Result<String, String> {
    let mut s = std::net::TcpStream::connect(addr).map_err(|e| e.to_string())?;
    write!(s, "POST /api HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
        .map_err(|e| e.to_string())?;
    let mut out = String::new();
    s.read_to_string(&mut out).map_err(|e| e.to_string())?;
    let (head, body) = out.split_once("\r\n\r\n").ok_or("no body")?;
    if !head.starts_with("HTTP/1.1 200") {
        return Err(head.to_string());
    }
    // the browser build may use the server from another origin
    if !head.contains("Access-Control-Allow-Origin: *") {
        return Err(format!("no CORS header: {head}"));
    }
    Ok(body.to_string())
}

#[test]
fn api_over_http() -> Result<(), String> {
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = server.server_addr().to_ip().ok_or("no ip address")?;
    let engine = kappa_gui_core::EngineHandle::spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || kappa_gui_server::serve(&server, &engine));
    let load = serde_json::json!({"request": "LoadProject", "args": {"files": [
        {"name": "m.ka", "content": "%agent: A(x{u p})\n%init: 100 A()\n%obs: 'Ap' |A(x{p})|\n'p' A(x{u}) -> A(x{p}) @ 1\n"}]}});
    let r = post(&addr, &load.to_string())?;
    assert!(r.starts_with(r#"{"Ok":{"response":"Project","value":{"ok":true"#), "{r}");
    let r = post(&addr, r#"{"request":"RunToPause","args":{"plot_period":0.5,"pause_condition":"[T] > 2","seed":3,"store_trace":false}}"#)?;
    assert!(r.contains(r#""seed":3"#), "{r}");
    let r = post(&addr, r#"{"request":"Plot","args":{"offset":null,"points":null}}"#)?;
    let v: serde_json::Value = serde_json::from_str(&r).map_err(|e| e.to_string())?;
    assert_eq!(v["Ok"]["value"]["legend"], serde_json::json!(["[T]", "Ap"]));
    assert_eq!(v["Ok"]["value"]["series"].as_array().map(Vec::len), Some(5), "{r}");
    let r = post(&addr, "{\"request\":\"Nope\"}")?;
    assert!(r.starts_with(r#"{"Err":"#), "{r}");
    Ok(())
}

/// The CORS preflight of a browser (`fetch` with `Content-Type:
/// application/json` from another origin)
#[test]
fn cors_preflight() -> Result<(), String> {
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| e.to_string())?;
    let addr = server.server_addr().to_ip().ok_or("no ip address")?;
    let engine = kappa_gui_core::EngineHandle::spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || kappa_gui_server::serve(&server, &engine));
    let mut s = std::net::TcpStream::connect(addr).map_err(|e| e.to_string())?;
    write!(
        s,
        "OPTIONS /api HTTP/1.1\r\nHost: x\r\nOrigin: http://elsewhere\r\nAccess-Control-Request-Method: POST\r\n\
         Access-Control-Request-Headers: content-type\r\nConnection: close\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    let mut out = String::new();
    s.read_to_string(&mut out).map_err(|e| e.to_string())?;
    assert!(out.starts_with("HTTP/1.1 204"), "{out}");
    for h in ["Access-Control-Allow-Origin: *", "Access-Control-Allow-Methods: POST, OPTIONS", "Access-Control-Allow-Headers: Content-Type"] {
        assert!(out.contains(h), "{h} missing: {out}");
    }
    Ok(())
}
