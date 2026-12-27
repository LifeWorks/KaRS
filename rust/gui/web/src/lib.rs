//! The Kappa GUI in a browser (step 15e, docs/rust-rewrite/GUI.md §4):
//! `index.html` loads this wasm module, whose start runs the egui app
//! (`kappa_gui_app::KappaApp`, the desktop app's code) in eframe's web
//! runner on the page's canvas (wgpu: WebGPU, or WebGL 2 where there is
//! none). Each project's engine is a Web Worker (`worker.js`, the
//! `kappa-gui-worker` module) behind `kappa_gui_core::EngineHandle`, so a
//! simulation never blocks the page. The workspace is kept in the
//! browser's `localStorage`; `?model=URL` opens a model, as the old UI.
//! Nothing on other targets.

#[cfg(target_arch = "wasm32")]
mod start {
    use std::sync::Arc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    /// The id of the page's canvas (`index.html`)
    pub const CANVAS: &str = "kappa_canvas";

    #[wasm_bindgen(start)]
    pub fn start() -> Result<(), JsValue> {
        let document = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let canvas: web_sys::HtmlCanvasElement =
            document.get_element_by_id(CANVAS).ok_or("no canvas")?.dyn_into().map_err(|_| "not a canvas")?;
        wasm_bindgen_futures::spawn_local(async move {
            let runner = eframe::WebRunner::new();
            let r = runner.start(canvas, eframe::WebOptions::default(), Box::new(create)).await;
            if let Some(d) = web_sys::window().and_then(|w| w.document()) {
                if let Some(l) = d.get_element_by_id("loading") {
                    l.remove();
                }
            }
            if let Err(e) = r {
                web_sys::console::error_1(&e);
                if let Some(b) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) {
                    let _ = b.insert_adjacent_html("beforeend", &format!("<p class=\"error\">The Kappa GUI could not start: {e:?}</p>"));
                }
            }
        });
        Ok(())
    }

    fn create(cc: &eframe::CreationContext<'_>) -> Result<Box<dyn eframe::App>, Box<dyn std::error::Error + Send + Sync>> {
        let ctx = cc.egui_ctx.clone();
        // every project's engine (a Web Worker) wakes the UI
        let factory: kappa_gui_app::app::EngineFactory = Arc::new(move || {
            let c = ctx.clone();
            kappa_gui_core::EngineHandle::spawn_with_waker(Some(Arc::new(move || c.request_repaint())))
        });
        let engine = factory()?;
        let mut app = kappa_gui_app::KappaApp::with_factory(engine, factory, None);
        // the workspace of the last visit (localStorage), then the model of
        // `?model=URL` in a project of its own
        let mut stored = false;
        if let Some(file) = kappa_gui_app::app::default_workspace_file() {
            stored = kappa_gui_app::web::storage_get(&file.display().to_string()).ok().flatten().is_some();
            app.open_workspace(file);
        }
        if let Some(url) = kappa_gui_app::web::model_parameter() {
            if stored {
                app.new_project();
            }
            app.open_url(url);
        }
        Ok(Box::new(app))
    }
}
