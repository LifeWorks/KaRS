//! The Kappa GUI as an egui/eframe app (Phase 15, docs/rust-rewrite/GUI.md).
//!
//! [`KappaApp`] is the whole UI; it talks in process to the engine thread
//! of kappa-gui-core (`EngineHandle::submit`: requests and answers over
//! channels, so the simulation never blocks the UI thread). The binary
//! (`kappa-gui`, `main.rs`) runs it in an eframe window; the tests run it
//! headless in an `egui_kittest` harness and drive it through its
//! accessibility tree.

pub mod app;
pub mod editor;
pub mod graph;
pub mod highlight;
pub mod plot;

pub use app::{KappaApp, ModelFile, Sim, Tab, Views};
