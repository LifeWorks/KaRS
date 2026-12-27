//! What the app does differently in a browser (the browser build, step
//! 15e, docs/rust-rewrite/GUI.md §4; `wasm32` only): files saved are
//! downloads, files opened are picked with the browser's file chooser
//! (`rfd`'s web dialog), URLs are fetched with `fetch`, and the workspace
//! is kept in the browser's `localStorage`.

use std::sync::mpsc;
use wasm_bindgen::JsCast;

fn js(e: wasm_bindgen::JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

/// Save `data` as a download named `name`
pub fn download(name: &str, data: &[u8]) -> Result<(), String> {
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(data).into());
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type("application/octet-stream");
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(js)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(js)?;
    let a: web_sys::HtmlAnchorElement = document.create_element("a").map_err(js)?.dyn_into().map_err(|_| "no anchor")?;
    a.set_href(&url);
    a.set_download(name);
    a.click();
    // the URL goes once the download has surely started
    let revoke = wasm_bindgen::closure::Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 60_000);
    Ok(())
}

/// A file picked: its name and text
pub type Picked = Result<(String, String), String>;

/// A file picked by the user, sent as (name, text) once read
pub fn pick_file(tx: mpsc::Sender<Picked>) {
    wasm_bindgen_futures::spawn_local(async move {
        let picked = rfd::AsyncFileDialog::new().add_filter("Kappa", &["ka"]).add_filter("All files", &["*"]).pick_file().await;
        if let Some(f) = picked {
            let bytes = f.read().await;
            let text = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", f.file_name()));
            let _ = tx.send(text.map(|t| (f.file_name(), t)));
        }
    });
}

async fn fetch(url: &str) -> Result<String, String> {
    let window = web_sys::window().ok_or("no window")?;
    let resp = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(url)).await.map_err(js)?;
    let resp: web_sys::Response = resp.dyn_into().map_err(|_| "not a response")?;
    if !resp.ok() {
        return Err(format!("{url}: HTTP {} {}", resp.status(), resp.status_text()));
    }
    let text = wasm_bindgen_futures::JsFuture::from(resp.text().map_err(js)?).await.map_err(js)?;
    text.as_string().ok_or_else(|| format!("{url}: not text"))
}

/// The text at `url` (the browser's `fetch`: the server must allow the
/// page's origin), sent once there
pub fn fetch_text(url: String, tx: mpsc::Sender<Result<String, String>>) {
    wasm_bindgen_futures::spawn_local(async move {
        let r = fetch(&url).await.map_err(|e| if e.starts_with(&url) { e } else { format!("{url}: {e}") });
        let _ = tx.send(r);
    });
}

fn storage() -> Result<web_sys::Storage, String> {
    web_sys::window().ok_or("no window")?.local_storage().map_err(js)?.ok_or_else(|| "no localStorage".to_string())
}

/// The value of `key` in `localStorage`
pub fn storage_get(key: &str) -> Result<Option<String>, String> {
    storage()?.get_item(key).map_err(js)
}

/// Set `key` to `value` in `localStorage`
pub fn storage_set(key: &str, value: &str) -> Result<(), String> {
    storage()?.set_item(key, value).map_err(js)
}

/// The `model` parameter of the page's URL (`?model=URL`, as the old UI)
pub fn model_parameter() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let params = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    params.get("model").filter(|m| !m.trim().is_empty())
}
