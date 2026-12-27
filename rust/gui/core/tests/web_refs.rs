//! The references of the browser build's engine test (`tests/wasm.rs`,
//! step 15e), checked here natively: `refs/web/abc_seed1_cli.csv` is the
//! KaSim CLI's plot, and the native engine's plot is it; the stories and
//! the KaSa maps of `refs/web/` are the native engine's (which
//! `tests/stories.rs` and `tests/views.rs` check against the KaStor and
//! KaSa CLIs). `KAPPA_GUI_UPDATE_REFS=1` writes the files instead.

#![cfg(not(target_arch = "wasm32"))]

#[path = "common/web.rs"]
mod web;

use kappa_gui_core::{Engine, ENGINE_STACK};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use web::R;

fn big<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    std::thread::Builder::new()
        .stack_size(ENGINE_STACK)
        .spawn(f)
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "panicked".to_string())?
}

fn refs(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/refs/web").join(name)
}

/// `text` is the reference file `name` (or becomes it, with
/// `KAPPA_GUI_UPDATE_REFS=1`)
fn check(name: &str, text: &str) -> R<()> {
    let p = refs(name);
    if std::env::var_os("KAPPA_GUI_UPDATE_REFS").is_some_and(|v| v == "1") {
        return std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()));
    }
    let r = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    if r != text {
        return Err(format!("{name} differs from the reference:\n{text}"));
    }
    Ok(())
}

/// The KaSim CLI's `data.csv` of abc.ka, `-seed 1 -l 100 -p 1`, without
/// its comment lines (the CLI in this process, on a big-stack thread)
fn kasim_cli() -> R<String> {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let dir = (0..).map(|i| base.join(format!("web-refs-{}-{i}", std::process::id()))).find(|d| !d.exists()).ok_or("no dir")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let model = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/models/abc.ka");
    let argv: Vec<String> = ["KaSim", "-i", &model.display().to_string(), "-seed", "1", "-l", "100", "-p", "1"]
        .iter()
        .map(|s| s.to_string())
        .chain(["-d".into(), dir.display().to_string(), "-o".into(), "data.csv".into(), "-mode".into(), "batch".into()])
        .collect();
    let code = big(move || Ok(kasim::run(&argv)))?;
    if code != 0 {
        return Err(format!("KaSim exit {code}"));
    }
    let text = std::fs::read_to_string(dir.join("data.csv")).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&dir);
    Ok(text.lines().filter(|l| !l.starts_with('#')).map(|l| format!("{l}\n")).collect())
}

#[test]
fn plot_reference_is_the_cli() -> R<()> {
    let cli = kasim_cli()?;
    check("abc_seed1_cli.csv", &cli)?;
    // and the native engine's plot is it (as the wasm engine's must be)
    let p = big(|| {
        let mut e = Engine::new();
        web::load(&mut e, web::ABC)?;
        web::run(&mut e, "[T] > 100", false)?;
        web::plot(&mut e)
    })?;
    assert_eq!(web::compare(&web::cli_cells(&cli), &p, 100.5)?, 101);
    Ok(())
}

#[test]
fn story_and_map_references() -> R<()> {
    let files: BTreeMap<String, String> = big(|| web::weak_stories(&mut Engine::new()))?;
    assert_eq!(files.len(), 4, "{:?}", files.keys());
    check("stories_weak.json", &serde_json::to_string_pretty(&files).map_err(|e| e.to_string())?)?;
    let (cm, im) = big(|| web::maps(&mut Engine::new()))?;
    check("contact_low.dot", &cm)?;
    check("influence_low.dot", &im)?;
    Ok(())
}
