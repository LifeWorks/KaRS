//! The few operating-system calls the tools make beyond `std`, with one
//! implementation per platform family (Phase 13: Linux, macOS, Windows).
//!
//! On Unix (Linux, macOS) the calls are the POSIX ones the OCaml runtime
//! and `Unix` library make, so the behaviour is the OCaml tools'. On
//! Windows they are the closest C-runtime or Win32 equivalents; the
//! differences are listed in `rust/README.md` ("Platforms"):
//!
//! - file and directory permissions are not set (Windows has no mode bits);
//! - `SIGINT` (Ctrl-C) is delivered through the C runtime's `signal`, and a
//!   blocking read of the standard input is not interrupted by it: the
//!   pause/break takes effect at the next event or input line;
//! - [`process_time`] is `GetProcessTimes` (user + kernel time), as OCaml's
//!   `Sys.time` on Windows.
//!
//! On `wasm32` (the GUI's browser build, docs/rust-rewrite/GUI.md step
//! 15e) there is no operating system: file descriptors read end of file
//! and writes are dropped, there is no `SIGINT` and no host name, the
//! clock is the browser's (`performance.now`, `Date`, through `web-time`
//! and `js-sys`), [`process_time`] is the time since its first call (no
//! processor time in a browser), [`strerror`] knows the common `errno`
//! texts of glibc, and [`random_bytes`] stands for `/dev/urandom`.

use std::os::raw::c_int;

/// `read(fd, buf, len)`: the number of bytes read, 0 at end of file, or a
/// negative number on error (`errno` / [`std::io::Error::last_os_error`]).
pub fn read_fd(fd: c_int, buf: &mut [u8]) -> isize {
    #[cfg(unix)]
    {
        // SAFETY: read(2) into a live buffer of that length
        unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) }
    }
    #[cfg(windows)]
    {
        let n = buf.len().min(c_int::MAX as usize) as std::os::raw::c_uint;
        // SAFETY: the CRT's _read into a live buffer of that length
        unsafe { libc::read(fd, buf.as_mut_ptr().cast(), n) as isize }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (fd, buf);
        0
    }
}

/// `write(fd, buf, len)`: the number of bytes written, or a negative
/// number on error.
pub fn write_fd(fd: c_int, buf: &[u8]) -> isize {
    #[cfg(unix)]
    {
        // SAFETY: write(2) from a live buffer of that length
        unsafe { libc::write(fd, buf.as_ptr().cast(), buf.len()) }
    }
    #[cfg(windows)]
    {
        let n = buf.len().min(c_int::MAX as usize) as std::os::raw::c_uint;
        // SAFETY: the CRT's _write from a live buffer of that length
        unsafe { libc::write(fd, buf.as_ptr().cast(), n) as isize }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = fd;
        buf.len() as isize
    }
}

/// Installs `handler` for `SIGINT`. On Unix with `sigaction` and no
/// `SA_RESTART`, so that a blocked `read` returns `EINTR` (as OCaml's
/// `Sys.catch_break`/`Sys.set_signal` do); on Windows with the C runtime's
/// `signal` (re-armed after each delivery: the CRT resets it).
///
/// The handler must be async-signal-safe (atomic stores only).
pub fn install_sigint(handler: extern "C" fn(c_int)) {
    #[cfg(unix)]
    {
        // SAFETY: installs the caller's async-signal-safe handler
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = handler as libc::sighandler_t;
            libc::sigemptyset(&mut sa.sa_mask);
            sa.sa_flags = 0;
            libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
        }
    }
    #[cfg(windows)]
    {
        // the handler of the first call (each binary installs one handler)
        static HANDLER: std::sync::OnceLock<extern "C" fn(c_int)> = std::sync::OnceLock::new();
        extern "C" fn trampoline(sig: c_int) {
            // SAFETY: re-arm (the CRT resets the disposition before calling us)
            unsafe { libc::signal(libc::SIGINT, trampoline as extern "C" fn(c_int) as libc::sighandler_t) };
            if let Some(f) = HANDLER.get() {
                f(sig);
            }
        }
        let _ = HANDLER.set(handler);
        // SAFETY: installs the trampoline above
        unsafe { libc::signal(libc::SIGINT, trampoline as extern "C" fn(c_int) as libc::sighandler_t) };
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = handler;
    }
}

/// `Sys.time ()`: the processor time used by the process, in seconds
/// (user + system). Unix: `getrusage(RUSAGE_SELF)`; Windows:
/// `GetProcessTimes`. 0 if the call fails.
pub fn process_time() -> f64 {
    #[cfg(unix)]
    {
        // SAFETY: getrusage only writes into the zeroed struct we pass
        unsafe {
            let mut ru: libc::rusage = std::mem::zeroed();
            if libc::getrusage(libc::RUSAGE_SELF, &mut ru) != 0 {
                return 0.;
            }
            let t = |tv: libc::timeval| tv.tv_sec as f64 + tv.tv_usec as f64 / 1e6;
            t(ru.ru_utime) + t(ru.ru_stime)
        }
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct FileTime {
            low: u32,
            high: u32,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut std::ffi::c_void;
            fn GetProcessTimes(
                process: *mut std::ffi::c_void,
                creation: *mut FileTime,
                exit: *mut FileTime,
                kernel: *mut FileTime,
                user: *mut FileTime,
            ) -> i32;
        }
        let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
        // SAFETY: the pseudo-handle of this process and four live structs
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
        if ok == 0 {
            return 0.;
        }
        let s = |t: &FileTime| ((u64::from(t.high) << 32) | u64::from(t.low)) as f64 / 1e7;
        s(&u) + s(&k)
    }
    #[cfg(target_arch = "wasm32")]
    {
        static START: std::sync::OnceLock<web_time::Instant> = std::sync::OnceLock::new();
        START.get_or_init(web_time::Instant::now).elapsed().as_secs_f64()
    }
}

/// `Unix.gethostname ()`, `None` on failure. Windows: `%COMPUTERNAME%`.
pub fn hostname() -> Option<Vec<u8>> {
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: the buffer and its length
        let r = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
        if r != 0 {
            return None;
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(buf[..n].to_vec())
    }
    #[cfg(windows)]
    {
        std::env::var_os("COMPUTERNAME").map(|v| v.as_encoded_bytes().to_vec())
    }
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
}

/// Broken-down time (`struct tm`), the fields the tools use.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tm {
    pub tm_sec: i64,
    pub tm_min: i64,
    pub tm_hour: i64,
    pub tm_mday: i64,
    pub tm_mon: i64,
    pub tm_year: i64,
}

/// `time(NULL)`: seconds since the epoch.
pub fn now() -> i64 {
    #[cfg(not(target_arch = "wasm32"))]
    // SAFETY: time(NULL)
    unsafe {
        libc::time(std::ptr::null_mut()) as i64
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
    }
}

/// `Unix.localtime t` (`local`, the browser's time zone) or `Unix.gmtime
/// t`, by a JavaScript `Date`
#[cfg(target_arch = "wasm32")]
pub fn tm_of(t: i64, local: bool) -> Tm {
    let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(t as f64 * 1000.));
    let f = |x: u32| i64::from(x);
    if local {
        Tm {
            tm_sec: f(d.get_seconds()),
            tm_min: f(d.get_minutes()),
            tm_hour: f(d.get_hours()),
            tm_mday: f(d.get_date()),
            tm_mon: f(d.get_month()),
            tm_year: f(d.get_full_year()) - 1900,
        }
    } else {
        Tm {
            tm_sec: f(d.get_utc_seconds()),
            tm_min: f(d.get_utc_minutes()),
            tm_hour: f(d.get_utc_hours()),
            tm_mday: f(d.get_utc_date()),
            tm_mon: f(d.get_utc_month()),
            tm_year: f(d.get_utc_full_year()) - 1900,
        }
    }
}

/// `Unix.localtime t` (`local`) or `Unix.gmtime t`.
#[cfg(not(target_arch = "wasm32"))]
pub fn tm_of(t: i64, local: bool) -> Tm {
    let t = t as libc::time_t;
    // SAFETY: localtime/gmtime (reentrant variants) only write into the
    // zeroed struct we pass
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        #[cfg(unix)]
        {
            if local {
                libc::localtime_r(&t, &mut tm);
            } else {
                libc::gmtime_r(&t, &mut tm);
            }
        }
        #[cfg(windows)]
        {
            if local {
                libc::localtime_s(&mut tm, &t);
            } else {
                libc::gmtime_s(&mut tm, &t);
            }
        }
    }
    Tm {
        tm_sec: i64::from(tm.tm_sec),
        tm_min: i64::from(tm.tm_min),
        tm_hour: i64::from(tm.tm_hour),
        tm_mday: i64::from(tm.tm_mday),
        tm_mon: i64::from(tm.tm_mon),
        tm_year: i64::from(tm.tm_year),
    }
}

/// `OpenOptions` with Unix permission bits `mode` (as `open(2)`'s third
/// argument); nothing on Windows.
pub fn open_mode(o: &mut std::fs::OpenOptions, mode: u32) -> &mut std::fs::OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(mode)
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        o
    }
}

/// `DirBuilder` with Unix permission bits `mode` (`mkdir(2)`); nothing on
/// Windows.
pub fn dir_mode(b: &mut std::fs::DirBuilder, mode: u32) -> &mut std::fs::DirBuilder {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(mode)
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        b
    }
}

/// `strerror(code)` (the C library's message for an `errno` value).
#[cfg(not(target_arch = "wasm32"))]
pub fn strerror(code: c_int) -> Vec<u8> {
    // SAFETY: strerror returns a NUL-terminated static (or thread-local)
    // string, copied at once
    unsafe {
        let p = libc::strerror(code);
        if p.is_null() {
            return Vec::new();
        }
        std::ffi::CStr::from_ptr(p).to_bytes().to_vec()
    }
}

/// `strerror(code)` on `wasm32`: glibc's texts of the common `errno`
/// values (there is no C library; I/O errors have no `errno` there)
#[cfg(target_arch = "wasm32")]
pub fn strerror(code: c_int) -> Vec<u8> {
    let s = match code {
        0 => "Success".to_string(),
        1 => "Operation not permitted".into(),
        2 => "No such file or directory".into(),
        5 => "Input/output error".into(),
        9 => "Bad file descriptor".into(),
        12 => "Cannot allocate memory".into(),
        13 => "Permission denied".into(),
        17 => "File exists".into(),
        20 => "Not a directory".into(),
        21 => "Is a directory".into(),
        22 => "Invalid argument".into(),
        24 => "Too many open files".into(),
        28 => "No space left on device".into(),
        32 => "Broken pipe".into(),
        _ => format!("Unknown error {code}"),
    };
    s.into_bytes()
}

/// Random bytes where the native tools read `/dev/urandom` (an unset
/// seed): `Math.random` (`wasm32` only)
#[cfg(target_arch = "wasm32")]
pub fn random_bytes(buf: &mut [u8]) {
    for b in buf {
        *b = (js_sys::Math::random() * 256.) as u8;
    }
}
