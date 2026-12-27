//! `kappa-gui [MODEL.ka | URL]`: the Kappa GUI (egui/eframe, wgpu renderer).
//! The workspace (projects, preferences) is kept in the platform's
//! configuration directory (`kappa_gui_app::app::default_workspace_file`).

// no console window next to the app's on Windows (release builds)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

/// The browser build is `kappa-gui-web` (its own wasm module)
#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().map(std::path::PathBuf::from);
    if args.next().is_some() || path.as_ref().is_some_and(|p| p.to_str().is_some_and(|s| s.starts_with('-'))) {
        eprintln!("usage: kappa-gui [MODEL.ka | URL]");
        std::process::exit(2);
    }
    // the app id is the name of the .desktop file (Wayland, packaging/)
    let mut viewport = egui::ViewportBuilder::default().with_title("Kappa").with_app_id("kappa-gui").with_inner_size([1280.0, 820.0]);
    match kappa_gui_app::window_icon() {
        Ok(icon) => viewport = viewport.with_icon(Arc::new(icon)),
        Err(e) => eprintln!("kappa-gui: {e}"),
    }
    let options = eframe::NativeOptions { viewport, ..Default::default() };
    eframe::run_native(
        "Kappa",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            // every project's engine wakes the UI
            let factory: kappa_gui_app::app::EngineFactory = Arc::new(move |spec: &kappa_gui_api::EngineSpec| {
                let c = ctx.clone();
                kappa_gui_core::EngineHandle::spawn_spec(spec, Some(Arc::new(move || c.request_repaint())))
            });
            let engine = factory(&kappa_gui_api::EngineSpec::InProcess)?;
            let mut app = kappa_gui_app::KappaApp::with_factory(engine, factory, None);
            // the workspace of the last run (projects, preferences), then
            // the model given, in a project of its own
            if let Some(file) = kappa_gui_app::app::default_workspace_file() {
                app.open_workspace(file);
            }
            if let Some(p) = path {
                if app.workspace_file.as_ref().is_some_and(|f| f.exists()) {
                    app.new_project();
                }
                app.open_path(p);
            }
            Ok(Box::new(app))
        }),
    )
}
