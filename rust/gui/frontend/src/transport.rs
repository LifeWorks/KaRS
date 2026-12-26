//! Sending a request to the engine: through Tauri's `invoke` (the `kappa`
//! command of kappa-gui-tauri) inside the desktop app, else `POST /api` to
//! the page's server (kappa-gui-server). Both answer the JSON of an
//! [`ApiResult`].

use kappa_gui_api::{ApiError, ApiResult, Request};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

/// `window.__TAURI__.core.invoke` (tauri.conf.json `withGlobalTauri`), if
/// the page runs in the Tauri shell
fn tauri_invoke() -> Option<js_sys::Function> {
    let w = web_sys::window()?;
    let tauri = js_sys::Reflect::get(&w, &"__TAURI__".into()).ok()?;
    let core = js_sys::Reflect::get(&tauri, &"core".into()).ok()?;
    js_sys::Reflect::get(&core, &"invoke".into()).ok()?.dyn_into().ok()
}

/// Whether the page runs in the desktop app
pub fn in_tauri() -> bool {
    tauri_invoke().is_some()
}

fn js_err(e: JsValue) -> ApiError {
    ApiError::msg(format!("transport: {}", e.as_string().unwrap_or_else(|| format!("{e:?}"))))
}

async fn via_tauri(invoke: js_sys::Function, r: &Request) -> Result<String, ApiError> {
    let req = serde_json::to_string(r).map_err(|e| ApiError::msg(e.to_string()))?;
    let args = js_sys::Object::new();
    js_sys::Reflect::set(&args, &"request".into(), &req.into()).map_err(js_err)?;
    let p: js_sys::Promise = invoke.call2(&JsValue::NULL, &"kappa".into(), &args).map_err(js_err)?.dyn_into().map_err(js_err)?;
    JsFuture::from(p).await.map_err(js_err)?.as_string().ok_or_else(|| ApiError::msg("transport: not a string"))
}

async fn via_http(r: &Request) -> Result<String, ApiError> {
    let body = serde_json::to_string(r).map_err(|e| ApiError::msg(e.to_string()))?;
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_body(&body.into());
    let rq = web_sys::Request::new_with_str_and_init("/api", &init).map_err(js_err)?;
    rq.headers().set("Content-Type", "application/json").map_err(js_err)?;
    let w = web_sys::window().ok_or_else(|| ApiError::msg("no window"))?;
    let resp: web_sys::Response = JsFuture::from(w.fetch_with_request(&rq)).await.map_err(js_err)?.dyn_into().map_err(js_err)?;
    if !resp.ok() {
        return Err(ApiError::msg(format!("HTTP {}", resp.status())));
    }
    JsFuture::from(resp.text().map_err(js_err)?).await.map_err(js_err)?.as_string().ok_or_else(|| ApiError::msg("not text"))
}

/// The engine's answer to `r`
pub async fn call(r: Request) -> ApiResult {
    let text = match tauri_invoke() {
        Some(f) => via_tauri(f, &r).await?,
        None => via_http(&r).await?,
    };
    serde_json::from_str::<ApiResult>(&text).map_err(|e| ApiError::msg(format!("bad answer: {e}")))?
}

/// `setTimeout` as a future
pub async fn sleep_ms(ms: i32) {
    let p = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, ms);
        }
    });
    let _ = JsFuture::from(p).await;
}
