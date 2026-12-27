//! The Kappa GUI as an egui/eframe app (Phase 15, docs/rust-rewrite/GUI.md).
//!
//! [`KappaApp`] is the whole UI; it talks in process to the engine thread
//! of kappa-gui-core (`EngineHandle::submit`: requests and answers over
//! channels, so the simulation never blocks the UI thread). The binary
//! (`kappa-gui`, `main.rs`) runs it in an eframe window; the tests run it
//! headless in an `egui_kittest` harness and drive it through its
//! accessibility tree. In a browser (wasm32, step 15e) the same app runs
//! in eframe's web runner (`kappa-gui-web`), its engines in Web Workers.

pub mod app;
pub mod editor;
pub mod graph;
pub mod highlight;
pub mod plot;
#[cfg(target_arch = "wasm32")]
pub mod web;

pub use app::{KappaApp, ModelFile, Sim, Tab, Views};

/// The app's icon (step 15f, `packaging/icon.svg` rendered at 256 px)
pub const ICON_PNG: &[u8] = include_bytes!("../../packaging/icon-256.png");

/// [`ICON_PNG`] as the window's icon (RGBA)
pub fn window_icon() -> Result<egui::IconData, String> {
    let mut r = png::Decoder::new(std::io::Cursor::new(ICON_PNG)).read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("icon: size")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!("icon: {:?} {:?}, not 8-bit RGBA", info.color_type, info.bit_depth));
    }
    buf.truncate(info.buffer_size());
    Ok(egui::IconData { rgba: buf, width: info.width, height: info.height })
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon() -> Result<(), String> {
        let i = super::window_icon()?;
        assert_eq!((i.width, i.height, i.rgba.len()), (256, 256, 256 * 256 * 4));
        // a transparent corner, an opaque centre
        assert_eq!(i.rgba[3], 0);
        let c = (128 * 256 + 128) * 4;
        assert_eq!(i.rgba[c + 3], 255);
        Ok(())
    }
}
