//! `KaSaIncremental` (Rust port of core/KaSa_rep/main/KaSaIncremental.ml):
//! the KaSa analysis of a model, then commands read on stdin that enable,
//! disable or patch the rules of the working set (see
//! `kasa::incremental`). (17e, uncommitted)

// see `kasa::malloc` (which also configures it)
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    std::hint::black_box(&kasa::malloc::INIT);
    let raw: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // the OCaml KaSaIncremental links `Lockstep` too (its initialiser
    // appends the `{"start":[args]}` header to `$KAPPA_LOCKSTEP`)
    let bytes: Vec<Vec<u8>> = raw.iter().skip(1).map(|a| a.as_encoded_bytes().to_vec()).collect();
    if let Err(e) = kappa_sim::lockstep::init(&bytes) {
        ocaml_compat::stdio::print_err(format!("Fatal error: exception {e}\n"));
        std::process::exit(2);
    }
    let argv: Vec<String> = raw.iter().map(|a| ocaml_compat::ostr::of_bytes(a.as_encoded_bytes())).collect();
    let code = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || kasa::run_incremental(&argv))
        .map(|h| h.join().unwrap_or(3))
        .unwrap_or(3);
    std::process::exit(code);
}
