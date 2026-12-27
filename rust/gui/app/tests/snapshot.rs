//! Image snapshots of the app (egui_kittest, wgpu renderer), compared
//! with tests/snapshots/*.png. Run only with `KAPPA_GUI_SNAPSHOTS=1`:
//! the pixels depend on the renderer (made with Mesa's lavapipe software
//! Vulkan on Linux, as CI's Linux job has it); elsewhere the test passes
//! without rendering. `UPDATE_SNAPSHOTS=true` rewrites the images.
//!
//! Step 15c changed the UI (file tabs, the new result tabs): its images
//! had new names (`*_15c`); the images of 15a-egui (`editor_error.png`,
//! `plot_seed1.png`) are no longer used and were removed. Step 15d
//! changed it again (the projects bar, the Stories tab): its images are
//! `*_15d`, plus the stories tab (`stories_15d`); the `*_15c` images are
//! no longer used.

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kappa_gui_app::{KappaApp, Sim};
use kappa_gui_core::EngineHandle;
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

/// One wgpu harness at a time: two at once on lavapipe crash the test
/// process (SIGSEGV, 375709)
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
    let _gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, None);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 760.0))
        .wgpu()
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app);
    // the editor with a located syntax error and its message
    h.get_by_label("Model").set_text_value_accesskit("%agent: A(x{u p)\n%init: 10 A()\n// a comment\n%obs: 'A' |A()|\n");
    wait(&mut h, "the error", |a| a.project_ok == Some(false) && !a.is_busy())?;
    h.snapshot("editor_error_15d");
    // abc.ka simulated to T = 100 with seed 1: the plot
    h.get_by_label("Model").set_text_value_accesskit(kappa_gui_app::app::DEFAULT_MODEL);
    wait(&mut h, "abc.ka", |a| a.project_ok == Some(true) && !a.is_busy())?;
    h.get_by_label("Seed").set_text_value_accesskit("1");
    let _ = h.run_ok();
    h.get_by_label("Start").click();
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    h.snapshot("plot_seed1_15d");
    // the contact map and the influence map of abc.ka (step 15c)
    h.get_by_label("Contact map").click();
    wait(&mut h, "the contact map", |a| a.views.contact_map.is_some() && !a.is_busy())?;
    h.snapshot("contact_map_15d");
    h.get_by_label("Influences").click();
    wait(&mut h, "the influence map", |a| a.views.influence_map.is_some() && !a.is_busy())?;
    h.snapshot("influence_map_15d");
    // the stories of abc.ka tracking Cpu and Cpp (step 15d)
    let model = kappa_gui_app::app::DEFAULT_MODEL
        .replace("%var: 'on_rate' 1.0E-4", "%var: 'on_rate' 1.0E-3")
        .replace("%init: 1000 A(),B()", "%init: 100 A(),B()")
        .replace("%init: 10000 C()", "%init: 1000 C()")
        + "%mod: [true] do $TRACK 'Cpu' [true];\n%mod: [true] do $TRACK 'Cpp' [true];\n";
    h.get_by_label("Stop").click();
    wait(&mut h, "stopped", |a| a.sim == Sim::None && !a.is_busy())?;
    h.get_by_label("Model").set_text_value_accesskit(&model);
    wait(&mut h, "the model", |a| a.project_ok == Some(true) && !a.is_busy())?;
    h.get_by_label("Pause condition").set_text_value_accesskit("[E] > 3000");
    h.get_by_label("Store trace").click();
    let _ = h.run_ok();
    h.get_by_label("Start").click();
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    h.get_by_label("Stories").click();
    let _ = h.run_ok();
    h.get_by_label("Launch").click();
    wait(&mut h, "the stories", |a| {
        let v = &a.views.stories;
        !v.launched && !v.state.running && !v.state.stories.is_empty() && !a.is_busy()
    })?;
    // KaStor's text progress bars are not in the log (the core drops them:
    // their number depends on the machine's speed); timings, if any, would
    // be: draw them as `#` so that the image does not depend on it
    let log = &mut h.state_mut().views.stories.state.log;
    *log = log.iter().map(|l| mask_decimals(l)).collect();
    let _ = h.run_ok();
    // a few glyphs at the clipped right edge of the log still move by a
    // subpixel between runs (14 to 83 pixels on lavapipe): allow 200
    h.snapshot_options("stories_15d", &egui_kittest::SnapshotOptions::new().max_failed_pixels(200));
    Ok(())
}

/// The plot's PNG export (needs a renderer: the screenshot of the next
/// frame, cut to the plot): abc.ka at T = 30, seed 1
#[test]
fn png_export() -> R<()> {
    if std::env::var("KAPPA_GUI_SNAPSHOTS").as_deref() != Ok("1") {
        eprintln!("png export skipped (KAPPA_GUI_SNAPSHOTS is not 1)");
        return Ok(());
    }
    let _gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let engine = EngineHandle::spawn().map_err(|e| e.to_string())?;
    let app = KappaApp::new(engine, None);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1200.0, 760.0))
        .wgpu()
        .build_ui_state(|ui: &mut egui::Ui, app: &mut KappaApp| app.show(ui), app);
    wait(&mut h, "abc.ka", |a| a.project_ok == Some(true) && !a.is_busy())?;
    h.get_by_label("Seed").set_text_value_accesskit("1");
    h.get_by_label("Pause condition").set_text_value_accesskit("[T] > 30");
    let _ = h.run_ok();
    h.get_by_label("Start").click();
    wait(&mut h, "the pause", |a| a.sim == Sim::Paused && !a.is_busy())?;
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("png-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("plot.png");
    let p2 = path.clone();
    h.state_mut().save_dialog = Box::new(move |_| Some(p2.clone()));
    h.get_by_label("Export PNG…").click();
    wait(&mut h, "the png", |a| !a.is_busy())?;
    let data = std::fs::read(&path).map_err(|e| format!("{e} ({:?})", h.state().messages))?;
    let mut r = png::Decoder::new(std::io::Cursor::new(data)).read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("size")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    // the plot's area: most of the central panel, not the whole window
    assert!(info.width > 300 && info.width < 1200 && info.height > 200 && info.height < 760, "{}x{}", info.width, info.height);
    // drawn: not one colour
    let first = &buf[0..4];
    assert!(buf.chunks(4).any(|p| p != first), "a blank image");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// `s` with each decimal number (digits around a `.`, with an exponent)
/// replaced by `#`
fn mask_decimals(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() {
            let mut j = i;
            while j < c.len() && (c[j].is_ascii_digit() || c[j] == '.' || ((c[j] == 'e' || c[j] == 'E') && j + 1 < c.len() && (c[j + 1].is_ascii_digit() || c[j + 1] == '-'))
                || (c[j] == '-' && j > i && (c[j - 1] == 'e' || c[j - 1] == 'E')))
            {
                j += 1;
            }
            let t: String = c[i..j].iter().collect();
            if t.contains('.') {
                out.push('#');
            } else {
                out.push_str(&t);
            }
            i = j;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}
