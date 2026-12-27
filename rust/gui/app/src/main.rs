//! `kappa-gui [MODEL.ka | URL]`: the Kappa GUI (egui/eframe, wgpu renderer)

use std::sync::Arc;

fn main() -> eframe::Result {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().map(std::path::PathBuf::from);
    if args.next().is_some() || path.as_ref().is_some_and(|p| p.to_str().is_some_and(|s| s.starts_with('-'))) {
        eprintln!("usage: kappa-gui [MODEL.ka | URL]");
        std::process::exit(2);
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Kappa").with_inner_size([1280.0, 820.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Kappa",
        options,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            let engine = kappa_gui_core::EngineHandle::spawn_with_waker(Some(Arc::new(move || ctx.request_repaint())))?;
            Ok(Box::new(kappa_gui_app::KappaApp::new(engine, path)))
        }),
    )
}
