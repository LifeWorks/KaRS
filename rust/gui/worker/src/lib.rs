//! The engine of the browser build (step 15e, docs/rust-rewrite/GUI.md
//! §4): this module is loaded by `web/worker.js` in a dedicated Web
//! Worker, where its start runs `kappa_gui_core::web::worker_main` (an
//! `Engine` answering the page's requests). Nothing on other targets.

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() -> Result<(), wasm_bindgen::JsValue> {
    kappa_gui_core::web::worker_main()
}
