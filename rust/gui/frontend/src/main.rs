//! The GUI front end (Leptos, client-side rendering). Built for wasm32 by
//! trunk; the same page runs in the Tauri shell and in a browser served
//! by kappa-gui-server (`transport`).

mod app;
mod highlight;
mod plot;
mod transport;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
