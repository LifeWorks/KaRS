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

    /// What `web/tests/browser.mjs` checks a remote engine with (step
    /// 15f): a project engine on the `kappa-gui-server` at `url` (the
    /// app's `EngineHandle`: `fetch`, from the page's origin, so through
    /// the server's CORS headers): `model` loaded, simulated with seed 1
    /// to T > 100, its plot as JSON
    #[wasm_bindgen]
    pub async fn kappa_remote_probe(url: String, model: String) -> Result<String, JsValue> {
        use kappa_gui_api::{EngineSpec, PlotLimit, ProjectFile, Request, Response, SimulationParameter};
        let err = |e: String| JsValue::from_str(&e);
        let h = kappa_gui_core::EngineHandle::spawn_spec(&EngineSpec::Http { url }, None).map_err(|e| err(e.to_string()))?;
        let files = vec![ProjectFile { name: "abc.ka".into(), content: model }];
        match ask(&h, Request::LoadProject { files }).await {
            Ok(Response::Project(p)) if p.ok => {}
            r => return Err(err(format!("LoadProject: {r:?}"))),
        }
        let p = SimulationParameter { plot_period: 1.0, pause_condition: "[T] > 100".into(), seed: Some(1), store_trace: false };
        ask(&h, Request::Stop).await.map_err(|e| err(e.to_string()))?;
        ask(&h, Request::RunToPause(p)).await.map_err(|e| err(e.to_string()))?;
        match ask(&h, Request::Plot(PlotLimit::default())).await {
            Ok(Response::Plot(p)) => serde_json::to_string(&p).map_err(|e| err(e.to_string())),
            r => Err(err(format!("Plot: {r:?}"))),
        }
    }

    async fn ask(h: &kappa_gui_core::EngineHandle, r: kappa_gui_api::Request) -> kappa_gui_api::ApiResult {
        let p = h.submit(r);
        loop {
            if let Some(a) = p.poll() {
                return a;
            }
            let wait = js_sys::Promise::new(&mut |ok, _| {
                if let Some(w) = web_sys::window() {
                    let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&ok, 20);
                }
            });
            let _ = wasm_bindgen_futures::JsFuture::from(wait).await;
        }
    }

    fn create(cc: &eframe::CreationContext<'_>) -> Result<Box<dyn eframe::App>, Box<dyn std::error::Error + Send + Sync>> {
        let ctx = cc.egui_ctx.clone();
        // every project's engine (a Web Worker) wakes the UI
        let factory: kappa_gui_app::app::EngineFactory = Arc::new(move |spec: &kappa_gui_api::EngineSpec| {
            let c = ctx.clone();
            kappa_gui_core::EngineHandle::spawn_spec(spec, Some(Arc::new(move || c.request_repaint())))
        });
        let engine = factory(&kappa_gui_api::EngineSpec::InProcess)?;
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
