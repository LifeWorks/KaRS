//! An [`Engine`] on its own thread, shared by the requests of a GUI
//! transport (Tauri commands, HTTP requests): `Send + Sync`, cheap to
//! clone.

use super::{Engine, ENGINE_STACK};
use kappa_gui_api::{ApiError, ApiResult, Request};
use std::panic::AssertUnwindSafe;
use std::sync::mpsc;

type Job = (Request, mpsc::Sender<ApiResult>);

#[derive(Clone)]
pub struct EngineHandle {
    tx: mpsc::Sender<Job>,
}

impl EngineHandle {
    /// Start the engine thread. It ends when the last handle is dropped.
    pub fn spawn() -> std::io::Result<EngineHandle> {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new().name("kappa-engine".into()).stack_size(ENGINE_STACK).spawn(move || run(rx))?;
        Ok(EngineHandle { tx })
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
fn run(rx: mpsc::Receiver<Job>) {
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
            None => {
                if std::panic::catch_unwind(AssertUnwindSafe(|| engine.step())).is_err() {
                    // an uncaught panic in the engine: start afresh
                    engine = Engine::new();
                }
            }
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
            }
        }
    }
}
