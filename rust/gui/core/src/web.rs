//! The engine in a browser (step 15e, docs/rust-rewrite/GUI.md §4): an
//! [`Engine`] in a dedicated Web Worker, behind the same
//! [`EngineHandle`]/[`Pending`] API as the native engine thread
//! (`handle.rs`), so the egui app is the same code on both.
//!
//! `wasm32-unknown-unknown` has no threads (std's `thread::spawn` fails;
//! wasm threads would need `SharedArrayBuffer`, cross-origin isolation
//! headers and a nightly `build-std`), so the engine thread becomes a
//! worker: a second wasm module (`kappa-gui-worker`, whose start calls
//! [`worker_main`]) in its own JavaScript realm. The page's module
//! ([`EngineHandle`], in the app's wasm) and the worker exchange the JSON
//! of the requests and answers ([`ToWorker`], [`FromWorker`]) with
//! `postMessage`. As on the engine thread, a running simulation runs by
//! slices of 0.1 s between two requests: after each slice the worker
//! yields to its event loop (a `MessageChannel` message to itself) so
//! that requests (`Pause`, `Progress`, ...) are answered between slices.
//!
//! Panics abort on `wasm32` (no unwinding without a nightly std): a panic
//! in the engine, or an OCaml exception that escapes KaSa (which unwinds
//! natively), kills the worker's wasm instance. The handle then answers
//! the requests waiting with an error and starts a fresh worker: the
//! project is reset, as the native engine thread resets it after a panic.
//!
//! A project whose engine is a `kappa-gui-server` (step 15f,
//! [`EngineSpec::Http`]) has no worker: each request is a `fetch` of the
//! server's `POST /api` (the server answers with CORS headers), the same
//! JSON as the native `remote::Http`. A spawned `KappaSwitchman` is not
//! possible in a browser.

use crate::Engine;
use kappa_gui_api::{ApiError, ApiResult, EngineSpec, Request};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::{mpsc, Arc};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// Called when an answer is there and when a running simulation pauses or
/// ends (e.g. `egui::Context::request_repaint`)
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// The script of the worker, relative to the page (`web/worker.js`)
pub const WORKER_SCRIPT: &str = "./worker.js";

/// A message of the page to the worker
#[derive(Debug, Serialize, Deserialize)]
pub struct ToWorker {
    pub id: u64,
    pub request: Request,
}

/// A message of the worker to the page: `ready` once (the worker listens),
/// then answers (`id`, `answer`) and wake-ups (`wake`: a running
/// simulation paused or ended)
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct FromWorker {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<ApiResult>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ready: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wake: bool,
}

fn js_error(e: JsValue) -> std::io::Error {
    std::io::Error::other(format!("{e:?}"))
}

// ---------------------------------------------------------------- the page

/// A handle on an engine running in a Web Worker; cheap to clone. The
/// worker ends when the last handle is dropped.
#[derive(Clone)]
pub struct EngineHandle {
    inner: Rc<Inner>,
}

/// The answer to an [`EngineHandle::submit`]ted request, once it is there
pub struct Pending {
    rx: mpsc::Receiver<ApiResult>,
}

impl Pending {
    /// The answer, if the engine has given it (never blocks)
    pub fn poll(&self) -> Option<ApiResult> {
        match self.rx.try_recv() {
            Ok(a) => Some(a),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(ApiError::msg("the engine is gone"))),
        }
    }
}

struct Inner {
    script: String,
    /// the `POST` URL of a `kappa-gui-server` (then there is no worker)
    http: Option<String>,
    waker: Option<Waker>,
    state: RefCell<State>,
}

struct State {
    worker: Option<web_sys::Worker>,
    /// the worker has said it listens
    ready: bool,
    /// requests sent before (their JSON)
    queue: Vec<String>,
    next: u64,
    waiting: HashMap<u64, mpsc::Sender<ApiResult>>,
    /// the worker's event handlers (kept alive with it)
    handlers: Vec<Closure<dyn FnMut(web_sys::Event)>>,
    /// the worker failed before it was ready (it does not load): every
    /// request gets this error
    failed: Option<String>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(w) = self.state.get_mut().worker.take() {
            w.terminate();
        }
    }
}

impl EngineHandle {
    /// Start an engine (its worker). It ends when the last handle is
    /// dropped.
    pub fn spawn() -> std::io::Result<EngineHandle> {
        Self::spawn_with_waker(None)
    }

    /// [`EngineHandle::spawn`] with a waker (see [`Waker`])
    pub fn spawn_with_waker(waker: Option<Waker>) -> std::io::Result<EngineHandle> {
        Self::spawn_script(WORKER_SCRIPT, waker)
    }

    /// [`EngineHandle::spawn_with_waker`] with the worker of `script` (a
    /// URL relative to the page)
    pub fn spawn_script(script: &str, waker: Option<Waker>) -> std::io::Result<EngineHandle> {
        Self::spawn_inner(script, None, waker)
    }

    /// An engine where `spec` says: a worker, or a `kappa-gui-server`
    /// (`fetch`); a `KappaSwitchman` is an error (no processes in a
    /// browser)
    pub fn spawn_spec(spec: &EngineSpec, waker: Option<Waker>) -> std::io::Result<EngineHandle> {
        match spec {
            EngineSpec::InProcess => Self::spawn_with_waker(waker),
            EngineSpec::Http { url } => {
                let url = url.trim().trim_end_matches('/');
                if !(url.starts_with("http://") || url.starts_with("https://")) {
                    return Err(std::io::Error::other(format!("not an http(s) URL: {url:?}")));
                }
                let url = if url.ends_with("/api") { url.to_string() } else { format!("{url}/api") };
                Self::spawn_inner(WORKER_SCRIPT, Some(url), waker)
            }
            EngineSpec::Agent { .. } => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "a KappaSwitchman agent cannot be started in a browser",
            )),
        }
    }

    fn spawn_inner(script: &str, http: Option<String>, waker: Option<Waker>) -> std::io::Result<EngineHandle> {
        let has_worker = http.is_none();
        let inner = Rc::new(Inner {
            script: script.to_string(),
            http,
            waker,
            state: RefCell::new(State {
                worker: None,
                ready: false,
                queue: Vec::new(),
                next: 0,
                waiting: HashMap::new(),
                handlers: Vec::new(),
                failed: None,
            }),
        });
        if has_worker {
            start_worker(&inner)?;
        }
        Ok(EngineHandle { inner })
    }

    /// Send a request without waiting for its answer
    pub fn submit(&self, r: Request) -> Pending {
        let (reply, rx) = mpsc::channel();
        if let Some(url) = &self.inner.http {
            match serde_json::to_string(&r) {
                Ok(body) => post_http(url.clone(), body, reply, self.inner.waker.clone()),
                Err(e) => {
                    let _ = reply.send(Err(ApiError::msg(format!("bad request: {e}"))));
                }
            }
            return Pending { rx };
        }
        let mut st = self.inner.state.borrow_mut();
        let id = st.next;
        st.next += 1;
        if let Some(f) = &st.failed {
            let _ = reply.send(Err(ApiError::msg(f.clone())));
            return Pending { rx };
        }
        match serde_json::to_string(&ToWorker { id, request: r }) {
            Ok(msg) => {
                st.waiting.insert(id, reply);
                if st.ready {
                    if let Some(w) = &st.worker {
                        if let Err(e) = w.post_message(&JsValue::from_str(&msg)) {
                            if let Some(reply) = st.waiting.remove(&id) {
                                let _ = reply.send(Err(ApiError::msg(format!("the engine is gone: {e:?}"))));
                            }
                        }
                    }
                } else {
                    st.queue.push(msg);
                }
            }
            Err(e) => {
                let _ = reply.send(Err(ApiError::msg(format!("bad request: {e}"))));
            }
        }
        Pending { rx }
    }
}

fn js_text(e: JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}

/// `POST url` with `body` (JSON), its text
async fn fetch_post(url: &str, body: &str) -> Result<String, String> {
    let opts = web_sys::RequestInit::new();
    opts.set_method("POST");
    opts.set_body(&JsValue::from_str(body));
    let headers = web_sys::Headers::new().map_err(js_text)?;
    headers.set("Content-Type", "application/json").map_err(js_text)?;
    opts.set_headers(&headers);
    let req = web_sys::Request::new_with_str_and_init(url, &opts).map_err(js_text)?;
    let window = web_sys::window().ok_or("no window")?;
    let resp = wasm_bindgen_futures::JsFuture::from(window.fetch_with_request(&req)).await.map_err(js_text)?;
    let resp: web_sys::Response = resp.dyn_into().map_err(|_| "not a response")?;
    if !resp.ok() {
        return Err(format!("HTTP {} {}", resp.status(), resp.status_text()));
    }
    let text = wasm_bindgen_futures::JsFuture::from(resp.text().map_err(js_text)?).await.map_err(js_text)?;
    text.as_string().ok_or_else(|| "not text".to_string())
}

/// A request to a `kappa-gui-server`: its answer to `reply`, then the
/// waker
fn post_http(url: String, body: String, reply: mpsc::Sender<ApiResult>, waker: Option<Waker>) {
    wasm_bindgen_futures::spawn_local(async move {
        let a = match fetch_post(&url, &body).await {
            Ok(t) => serde_json::from_str::<ApiResult>(&t)
                .unwrap_or_else(|e| Err(ApiError::msg(format!("{url}: bad answer: {e}")))),
            Err(e) => Err(ApiError::msg(format!("{url}: {e}"))),
        };
        let _ = reply.send(a);
        if let Some(w) = waker {
            w();
        }
    });
}

fn start_worker(inner: &Rc<Inner>) -> std::io::Result<()> {
    let opts = web_sys::WorkerOptions::new();
    opts.set_type(web_sys::WorkerType::Module);
    let worker = web_sys::Worker::new_with_options(&inner.script, &opts).map_err(js_error)?;
    let weak = Rc::downgrade(inner);
    let on_msg = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
        if let (Some(inner), Some(e)) = (weak.upgrade(), e.dyn_ref::<web_sys::MessageEvent>()) {
            if let Some(s) = e.data().as_string() {
                on_message(&inner, &s);
            }
        }
    });
    let weak = Rc::downgrade(inner);
    let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
        e.prevent_default();
        let what = e.dyn_ref::<web_sys::ErrorEvent>().map(|e| e.message()).unwrap_or_default();
        restart(&weak, &what);
    });
    worker.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
    worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
    let mut st = inner.state.borrow_mut();
    st.worker = Some(worker);
    st.ready = false;
    st.handlers = vec![on_msg, on_error];
    Ok(())
}

/// The worker died (a panic, an escaping exception): the requests waiting
/// get an error, and a fresh worker takes its place. A worker that dies
/// before it is ready (it does not load) is not replaced: every request
/// gets the error.
fn restart(weak: &Weak<Inner>, what: &str) {
    let Some(inner) = weak.upgrade() else { return };
    let (waiting, old, handlers, was_ready) = {
        let mut st = inner.state.borrow_mut();
        st.queue.clear();
        (std::mem::take(&mut st.waiting), st.worker.take(), std::mem::take(&mut st.handlers), st.ready)
    };
    if let Some(w) = old {
        w.terminate();
    }
    let msg = if was_ready {
        format!("engine failure (the project was reset): {what}")
    } else {
        format!("the engine ({}) did not start: {what}", inner.script)
    };
    web_sys::console::error_1(&msg.clone().into());
    for (_, reply) in waiting {
        let _ = reply.send(Err(ApiError::msg(msg.clone())));
    }
    // one of the handlers is running (the error's): not dropped
    for h in handlers {
        h.forget();
    }
    if !was_ready {
        inner.state.borrow_mut().failed = Some(msg);
    } else if let Err(e) = start_worker(&inner) {
        let m = format!("kappa: cannot restart the engine: {e}");
        web_sys::console::error_1(&m.clone().into());
        inner.state.borrow_mut().failed = Some(m);
    }
    if let Some(w) = &inner.waker {
        w();
    }
}

fn on_message(inner: &Rc<Inner>, s: &str) {
    let m: FromWorker = match serde_json::from_str(s) {
        Ok(m) => m,
        Err(e) => {
            web_sys::console::error_1(&format!("kappa: bad message of the engine: {e}").into());
            return;
        }
    };
    {
        let mut st = inner.state.borrow_mut();
        if m.ready {
            st.ready = true;
            let queue = std::mem::take(&mut st.queue);
            if let Some(w) = &st.worker {
                for q in queue {
                    let _ = w.post_message(&JsValue::from_str(&q));
                }
            }
        }
        if let (Some(id), Some(a)) = (m.id, m.answer) {
            if let Some(reply) = st.waiting.remove(&id) {
                let _ = reply.send(a);
            }
        }
    }
    if let Some(w) = &inner.waker {
        w();
    }
}

// -------------------------------------------------------------- the worker

struct WorkerState {
    engine: Engine,
    /// a slice of the running simulation is scheduled
    scheduled: bool,
    scope: web_sys::DedicatedWorkerGlobalScope,
    /// `port2` posts to `port1`, whose handler runs a slice
    port: web_sys::MessagePort,
}

thread_local! {
    static WORKER: RefCell<Option<WorkerState>> = const { RefCell::new(None) };
}

fn post(scope: &web_sys::DedicatedWorkerGlobalScope, m: &FromWorker) {
    match serde_json::to_string(m) {
        Ok(s) => {
            let _ = scope.post_message(&JsValue::from_str(&s));
        }
        Err(e) => web_sys::console::error_1(&format!("kappa engine: bad answer: {e}").into()),
    }
}

/// Schedule the next slice of the running simulation (after the messages
/// already waiting)
fn schedule(w: &mut WorkerState) {
    if w.engine.is_running() && !w.scheduled {
        w.scheduled = true;
        let _ = w.port.post_message(&JsValue::NULL);
    }
}

fn on_request(data: JsValue) {
    WORKER.with(|cell| {
        let mut g = cell.borrow_mut();
        let Some(w) = g.as_mut() else { return };
        let Some(s) = data.as_string() else { return };
        let m = match serde_json::from_str::<ToWorker>(&s) {
            Ok(m) => m,
            Err(e) => {
                web_sys::console::error_1(&format!("kappa engine: bad request: {e}").into());
                return;
            }
        };
        let answer = w.engine.handle(m.request);
        post(&w.scope, &FromWorker { id: Some(m.id), answer: Some(answer), ..FromWorker::default() });
        schedule(w);
    })
}

fn on_slice() {
    WORKER.with(|cell| {
        let mut g = cell.borrow_mut();
        let Some(w) = g.as_mut() else { return };
        w.scheduled = false;
        if !w.engine.is_running() {
            return;
        }
        if w.engine.step() {
            schedule(w);
        } else {
            // paused or ended
            post(&w.scope, &FromWorker { wake: true, ..FromWorker::default() });
        }
    })
}

/// The worker's side (`kappa-gui-worker`'s start): an [`Engine`] that
/// answers the page's messages, then says it is ready
pub fn worker_main() -> Result<(), JsValue> {
    let scope: web_sys::DedicatedWorkerGlobalScope = js_sys::global().dyn_into()?;
    let channel = web_sys::MessageChannel::new()?;
    let on_slice = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| on_slice());
    channel.port1().set_onmessage(Some(on_slice.as_ref().unchecked_ref()));
    on_slice.forget();
    let on_msg = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(|e: web_sys::MessageEvent| on_request(e.data()));
    scope.set_onmessage(Some(on_msg.as_ref().unchecked_ref()));
    on_msg.forget();
    let port = channel.port2();
    WORKER.with(|cell| {
        *cell.borrow_mut() = Some(WorkerState { engine: Engine::new(), scheduled: false, scope: scope.clone(), port })
    });
    post(&scope, &FromWorker { ready: true, ..FromWorker::default() });
    Ok(())
}
