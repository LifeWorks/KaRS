//! An [`Engine`] on its own thread, shared by the requests of a GUI
//! transport (the egui app, HTTP requests): `Send + Sync`, cheap to
//! clone.
//!
//! [`EngineHandle::call`] waits for the answer (HTTP, tests);
//! [`EngineHandle::submit`] does not (the egui app: its UI thread must
//! never wait for the engine, which answers between two 0.1 s slices of a
//! running simulation): it returns a [`Pending`] answer that the UI polls
//! each frame, and the engine calls the handle's waker (the app's
//! `request_repaint`) once the answer is there.

use super::{Engine, ENGINE_STACK};
use kappa_gui_api::{ApiError, ApiResult, Request};
use std::panic::AssertUnwindSafe;
use std::sync::{mpsc, Arc};

type Job = (Request, mpsc::Sender<ApiResult>);

/// Called by the engine thread after each answer and when a running
/// simulation pauses or ends (e.g. `egui::Context::request_repaint`)
pub type Waker = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct EngineHandle {
    tx: mpsc::Sender<Job>,
}

/// The answer to a [`EngineHandle::submit`]ted request, once it is there
pub struct Pending {
    rx: mpsc::Receiver<ApiResult>,
}

impl Pending {
    /// The answer, if the engine has given it (never blocks)
    pub fn poll(&self) -> Option<ApiResult> {
        match self.rx.try_recv() {
            Ok(a) => Some(a),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(ApiError::msg("the engine thread is gone"))),
        }
    }

    /// Wait for the answer (tests)
    pub fn wait(self) -> ApiResult {
        self.rx.recv().map_err(|_| ApiError::msg("the engine thread is gone"))?
    }
}

impl EngineHandle {
    /// Start the engine thread. It ends when the last handle is dropped.
    pub fn spawn() -> std::io::Result<EngineHandle> {
        Self::spawn_with_waker(None)
    }

    /// [`EngineHandle::spawn`] with a waker (see [`Waker`])
    pub fn spawn_with_waker(waker: Option<Waker>) -> std::io::Result<EngineHandle> {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("kappa-engine".into())
            .stack_size(ENGINE_STACK)
            .spawn(move || run(rx, waker))?;
        Ok(EngineHandle { tx })
    }

    /// Send a request without waiting for its answer
    pub fn submit(&self, r: Request) -> Pending {
        let (reply, rx) = mpsc::channel();
        // a send to a gone thread drops `reply`: the answer is then
        // "the engine thread is gone"
        let _ = self.tx.send((r, reply));
        Pending { rx }
    }

    /// Answer one request (waits for the engine; a running simulation is
    /// interrupted between two of its slices)
    pub fn call(&self, r: Request) -> ApiResult {
        let (reply, answer) = mpsc::channel();
        self.tx.send((r, reply)).map_err(|_| ApiError::msg("the engine thread is gone"))?;
        answer.recv().map_err(|_| ApiError::msg("the engine thread is gone"))?
    }

    /// The command layer of every transport: the JSON of a [`Request`] in,
    /// the JSON of its [`ApiResult`] out (a request that does not decode
    /// is an `Err` answer)
    pub fn call_json(&self, request: &str) -> String {
        let r: ApiResult = match serde_json::from_str::<Request>(request) {
            Ok(req) => self.call(req),
            Err(e) => Err(ApiError::msg(format!("bad request: {e}"))),
        };
        match serde_json::to_string(&r) {
            Ok(s) => s,
            Err(e) => serde_json::to_string(&ApiResult::Err(ApiError::msg(format!("bad answer: {e}"))))
                .unwrap_or_else(|_| "{\"Err\":{\"messages\":[]}}".into()),
        }
    }
}

/// The engine loop: answer the requests; while a simulation runs, run it
/// slice by slice when no request waits (the agent's `Lwt` loop)
fn run(rx: mpsc::Receiver<Job>, waker: Option<Waker>) {
    let wake = || {
        if let Some(w) = &waker {
            w();
        }
    };
    let mut engine = Engine::new();
    loop {
        let job = if engine.is_running() {
            match rx.try_recv() {
                Ok(j) => Some(j),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(j) => Some(j),
                Err(_) => return,
            }
        };
        match job {
            None => match std::panic::catch_unwind(AssertUnwindSafe(|| engine.step())) {
                Ok(true) => {}
                // paused or ended
                Ok(false) => wake(),
                Err(_) => {
                    // an uncaught panic in the engine: start afresh
                    engine = Engine::new();
                    wake();
                }
            },
            Some((r, reply)) => {
                let a = match std::panic::catch_unwind(AssertUnwindSafe(|| engine.handle(r))) {
                    Ok(a) => a,
                    Err(p) => {
                        engine = Engine::new();
                        let what = p
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_default();
                        Err(ApiError::msg(format!("engine failure (the project was reset): {what}")))
                    }
                };
                let _ = reply.send(a);
                wake();
            }
        }
    }
}
