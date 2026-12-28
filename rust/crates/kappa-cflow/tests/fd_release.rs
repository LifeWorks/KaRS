//! A story parameter and a trace read do not keep descriptors open (17g):
//! `build_parameter` opens `compression_status.txt` for KaSim-called
//! compressions, and the channel used to stay in the registry of open
//! channels for ever, so `ub155_canonical`, which builds 12000 parameters,
//! died on macOS (256 descriptors by default) with `Too many open files`;
//! the GUI computes stories in one process the same way.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test helpers

use kappa_cflow::cflow_handler as h;
use kappa_params::kappa_files;
use kappa_params::remanent_parameters_sig::CalledFrom;
use kappa_trace::read::{fold_trace_file, TraceError};
use std::path::PathBuf;
use std::rc::Rc;

// one test function: the limit is process-wide
#[test]
fn parameters_and_trace_reads_release_descriptors() {
    let dir = std::env::temp_dir().join(format!("fd_release_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    kappa_files::set_dir(dir.to_str().unwrap());
    let trace = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/integration/cflows/side-effects3/output/trace.json.ref");
    #[cfg(unix)]
    {
        let mut r = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: plain getrlimit/setrlimit on a local struct
        unsafe {
            assert_eq!(libc::getrlimit(libc::RLIMIT_NOFILE, &mut r), 0);
            r.rlim_cur = libc::rlim_t::from(64u32).min(r.rlim_max);
            assert_eq!(libc::setrlimit(libc::RLIMIT_NOFILE, &r), 0);
        }
    }
    let mut after_first = 0;
    for i in 0..1100 {
        let p = h::build_parameter(CalledFrom::KaSim, None, true, true, true).unwrap_or_else(|e| panic!("parameter {i}: {e:?}"));
        let (env, _) = fold_trace_file::<(), TraceError>(trace.to_str().unwrap(), |_, (), _| Ok(()), |_| Ok(()))
            .unwrap_or_else(|e| panic!("trace {i}: {e:?}"));
        let hd = h::init_handler(Rc::new(env)).unwrap();
        drop((p, hd));
        if i == 0 {
            after_first = kappa_logging::channel::registered_channels();
        }
    }
    // the registry does not grow (one channel of the first round may stay
    // alive in a process-wide table)
    assert_eq!(kappa_logging::channel::registered_channels(), after_first);
}
