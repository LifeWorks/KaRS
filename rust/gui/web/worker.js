// The engine of one project of the Kappa GUI (docs/rust-rewrite/GUI.md,
// step 15e), in a dedicated module Web Worker: the kappa_gui_worker wasm
// module, whose start (kappa_gui_core::web::worker_main) answers the
// page's requests (JSON, postMessage) and then posts {"ready":true}.
import init from "./kappa_gui_worker.js";

init().catch((e) => {
  // the page sees the worker fail (its error event) and says so
  setTimeout(() => { throw e; });
});
