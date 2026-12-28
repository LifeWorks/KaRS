//! File channels dropped without `close_out` release their descriptor
//! (17g: the macOS CI ran out of descriptors, 256 by default, in
//! `kappa-cflow`'s UB-155 test, which builds a story parameter, and so opens
//! `compression_status.txt`, 12000 times), and a channel dropped with
//! buffered bytes is still flushed at exit, as OCaml's finalizer keeps it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // test helpers

use kappa_logging::channel::{self, OutChannel};

/// Lower the soft limit of open descriptors (unix), so that a leak fails fast
fn lower_fd_limit(n: u32) {
    #[cfg(unix)]
    {
        let mut r = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: plain getrlimit/setrlimit on a local struct
        unsafe {
            assert_eq!(libc::getrlimit(libc::RLIMIT_NOFILE, &mut r), 0);
            r.rlim_cur = libc::rlim_t::from(n).min(r.rlim_max);
            assert_eq!(libc::setrlimit(libc::RLIMIT_NOFILE, &r), 0);
        }
    }
    #[cfg(not(unix))]
    let _ = n;
}

// one test function: the limit is process-wide
#[test]
fn dropped_channels_release_their_descriptors() {
    let dir = std::env::temp_dir().join(format!("channel_fds_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("out.txt");
    let name = f.to_str().unwrap();
    let base = channel::registered_channels();
    lower_fd_limit(64);
    for i in 0..3000 {
        let c = OutChannel::open_out(name).unwrap_or_else(|e| panic!("open {i}: {e:?}"));
        let _shared = c.clone();
    }
    assert_eq!(channel::registered_channels(), base);

    // closed explicitly: unregistered, the bytes written
    let c = OutChannel::open_out(name).unwrap();
    c.output_string("closed\n");
    c.close_out();
    assert_eq!(channel::registered_channels(), base);
    assert_eq!(std::fs::read(&f).unwrap(), b"closed\n");

    // dropped with buffered bytes: kept (and its descriptor) until flush_all
    let g = dir.join("orphan.txt");
    let c = OutChannel::open_out(g.to_str().unwrap()).unwrap();
    c.output_string("orphan\n");
    drop(c);
    assert_eq!(channel::registered_channels(), base + 1);
    assert_eq!(std::fs::read(&g).unwrap(), b"");
    channel::flush_all();
    assert_eq!(std::fs::read(&g).unwrap(), b"orphan\n");
    // a second flush writes nothing more
    channel::flush_all();
    assert_eq!(std::fs::read(&g).unwrap(), b"orphan\n");
    let _ = std::fs::remove_file(&f);
    let _ = std::fs::remove_file(&g);
    let _ = std::fs::remove_dir(&dir);
}
