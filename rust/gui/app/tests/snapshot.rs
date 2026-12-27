//! Image snapshots of the app (egui_kittest, wgpu renderer), compared
//! with tests/snapshots/*.png. Run only with `KAPPA_GUI_SNAPSHOTS=1`:
//! the pixels depend on the renderer (made with Mesa's lavapipe software
//! Vulkan on Linux, as CI's Linux job has it); elsewhere the test passes
//! without rendering. `UPDATE_SNAPSHOTS=true` rewrites the images.

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kappa_gui_app::{KappaApp, Sim};
use kappa_gui_core::EngineHandle;
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

fn wait(h: &mut Harness<'_, KappaApp>, what: &str, cond: impl Fn(&KappaApp) -> bool) -> R<()> {
    let t0 = Instant::now();
    loop {
        let _ = h.run_ok();
        if cond(h.state()) {
            return Ok(());
        }
        if t0.elapsed() > Duration::from_secs(300) {
            return Err(format!("timeout waiting for {what}"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn snapshots() -> R<()> {
    if std::env::var("KAPPA_GUI_SNAPSHOTS").as_deref() != Ok("1") {
        eprintln!("snapshots skipped (KAPPA_GUI_SNAPSHOTS is not 1)");
        return Ok(());
    }
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, None);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 760.0))
        .wgpu()
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app);
    // the editor with a located syntax error and its message
    h.get_by_label("Model").set_text_value_accesskit("%agent: A(x{u p)\n%init: 10 A()\n// a comment\n%obs: 'A' |A()|\n");
    wait(&mut h, "the error", |a| a.project_ok == Some(false) && !a.is_busy())?;
    h.snapshot("editor_error");
    // abc.ka simulated to T = 100 with seed 1: the plot
    h.get_by_label("Model").set_text_value_accesskit(kappa_gui_app::app::DEFAULT_MODEL);
    wait(&mut h, "abc.ka", |a| a.project_ok == Some(true) && !a.is_busy())?;
    h.get_by_label("Seed").set_text_value_accesskit("1");
    let _ = h.run_ok();
    h.get_by_label("Start").click();
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    h.snapshot("plot_seed1");
    Ok(())
}
