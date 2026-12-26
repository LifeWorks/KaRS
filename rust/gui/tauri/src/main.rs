//! `kappa-gui`: the desktop app. The window shows the front end
//! (frontend/dist, embedded at build time: build it with trunk first);
//! its one command, `kappa`, takes the JSON of a kappa-gui-api request and
//! answers the JSON of its result, from the engine thread
//! (kappa-gui-core's command layer, the same as kappa-gui-server's
//! `POST /api`).

// no console window on Windows release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use kappa_gui_core::EngineHandle;

/// The engine's answer, off the main thread (a request waits for the
/// engine, which may be between two slices of a simulation)
#[tauri::command]
async fn kappa(engine: tauri::State<'_, EngineHandle>, request: String) -> Result<String, String> {
    let e = engine.inner().clone();
    let answer = tauri::async_runtime::spawn_blocking(move || {
        let a = e.call_json(&request);
        // KAPPA_GUI_TRACE: each request and the start of its answer on
        // stderr (the smoke test of the shell)
        if std::env::var_os("KAPPA_GUI_TRACE").is_some() {
            let cut = |s: &str| s.chars().take(160).collect::<String>();
            eprintln!("kappa-gui: {} => {}", cut(&request), cut(&a));
        }
        a
    });
    answer.await.map_err(|e| e.to_string())
}

fn main() {
    let engine = match EngineHandle::spawn() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("kappa-gui: cannot start the engine thread: {e}");
            std::process::exit(1)
        }
    };
    let r = tauri::Builder::default()
        .manage(engine)
        .invoke_handler(tauri::generate_handler![kappa])
        .run(tauri::generate_context!());
    if let Err(e) = r {
        eprintln!("kappa-gui: {e}");
        std::process::exit(1)
    }
}
