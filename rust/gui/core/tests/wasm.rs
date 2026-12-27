//! The engine compiled to wasm32 (the browser build, step 15e), run by
//! `wasm-bindgen-test-runner` (Node.js): the same requests as the native
//! engine, the same answers. The plot of abc.ka for seed 1 is the KaSim
//! CLI's (`refs/web/abc_seed1_cli.csv`, checked against the CLI by
//! `tests/web_refs.rs`); KaStor's weak stories (computed in memory:
//! `ocaml_compat::memfs`) and KaSa's contact and influence maps are the
//! native engine's, which `tests/stories.rs` and `tests/views.rs` check
//! against the KaStor and KaSa CLIs.
//!
//! `cargo test --target wasm32-unknown-unknown -p kappa-gui-core --test
//! wasm` with `CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=
//! wasm-bindgen-test-runner` (GUI.md §7).

#![cfg(target_arch = "wasm32")]

#[path = "common/web.rs"]
mod web;

use kappa_gui_core::Engine;
use std::collections::BTreeMap;
use wasm_bindgen::JsValue;
use wasm_bindgen_test::wasm_bindgen_test;

fn js<T>(r: web::R<T>) -> Result<T, JsValue> {
    r.map_err(|e| JsValue::from_str(&e))
}

fn ensure(ok: bool, what: impl FnOnce() -> String) -> Result<(), JsValue> {
    if ok {
        Ok(())
    } else {
        Err(JsValue::from_str(&what()))
    }
}

/// The plot of a simulation in wasm is the KaSim CLI's for the same seed
#[wasm_bindgen_test]
fn plot_equals_kasim_cli() -> Result<(), JsValue> {
    let mut e = Engine::new();
    js(web::load(&mut e, web::ABC))?;
    js(web::run(&mut e, "[T] > 100", false))?;
    let p = js(web::plot(&mut e))?;
    let n = js(web::compare(&web::cli_cells(web::CLI_PLOT), &p, 100.5))?;
    ensure(n == 101, || format!("{n} lines compared"))?;
    // the comparison sees another seed
    let mut e = Engine::new();
    js(web::load(&mut e, web::ABC))?;
    let p42 = kappa_gui_api::SimulationParameter {
        plot_period: 1.0,
        pause_condition: "[T] > 100".into(),
        seed: Some(42),
        store_trace: false,
    };
    js(e.handle(kappa_gui_api::Request::RunToPause(p42)).map_err(|e| e.to_string()))?;
    let p = js(web::plot(&mut e))?;
    ensure(web::compare(&web::cli_cells(web::CLI_PLOT), &p, 100.5).is_err(), || "seed 42 has seed 1's plot".into())
}

/// KaStor in wasm (files in memory): the native engine's story files
#[wasm_bindgen_test]
fn weak_stories_equal_native() -> Result<(), JsValue> {
    let files = js(web::weak_stories(&mut Engine::new()))?;
    let want: BTreeMap<String, String> = serde_json::from_str(web::STORIES).map_err(|e| JsValue::from_str(&e.to_string()))?;
    ensure(files == want, || format!("stories: {:?} != {:?}", files.keys(), want.keys()))
}

/// KaSa in wasm: the native engine's contact and influence maps
#[wasm_bindgen_test]
fn kasa_maps_equal_native() -> Result<(), JsValue> {
    let (cm, im) = js(web::maps(&mut Engine::new()))?;
    ensure(cm == web::CONTACT_LOW, || format!("contact map:\n{cm}"))?;
    ensure(im == web::INFLUENCE_LOW, || format!("influence map:\n{im}"))
}
