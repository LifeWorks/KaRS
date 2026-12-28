//! `kars` as a program: help, version, unknown tools and, on Unix, the
//! dispatch to a tool next to it (a stand-in script copied with kars into a
//! directory of its own). One test function: executables written while
//! another test thread forks a child can fail to start with ETXTBSY ("Text
//! file busy"), so nothing here runs concurrently.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn kars() -> &'static str {
    env!("CARGO_BIN_EXE_kars")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

/// A new directory below cargo's temporary directory of the tests
fn scratch(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("kars-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap_or_else(|e| unreachable!("{}: {e}", d.display()));
    d
}

fn run(exe: &Path, args: &[&str]) -> Output {
    Command::new(exe).args(args).output().unwrap_or_else(|e| unreachable!("{}: {e}", exe.display()))
}

#[test]
fn cli() {
    help_and_version();
    unknown_and_missing_tools();
    #[cfg(unix)]
    runs_the_tool_next_to_it();
}

fn help_and_version() {
    let h = run(Path::new(kars()), &[]);
    assert!(h.status.success());
    let s = out(&h);
    assert!(s.starts_with(&format!("KaRS {}", kars::VERSION)), "{s}");
    for (t, _) in kars::TOOLS {
        assert!(s.contains(t), "{t}: {s}");
    }
    assert_eq!(out(&run(Path::new(kars()), &["--help"])), s);
    let v = run(Path::new(kars()), &["--version"]);
    assert!(v.status.success());
    assert_eq!(out(&v), format!("kars {}\n", kars::VERSION));
}

fn unknown_and_missing_tools() {
    let d = scratch("missing");
    let exe = d.join(kars::exe_name("kars"));
    std::fs::copy(kars(), &exe).unwrap_or_else(|e| unreachable!("{e}"));
    let u = run(&exe, &["KaFoo"]);
    assert_eq!(u.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&u.stderr).contains("KaFoo is not a tool"));
    let m = run(&exe, &["KaSim", "--version"]);
    assert_eq!(m.status.code(), Some(127));
    assert!(String::from_utf8_lossy(&m.stderr).contains("KaSim not found next to kars"));
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
fn runs_the_tool_next_to_it() {
    use std::os::unix::fs::PermissionsExt;
    let d = scratch("run");
    let exe = d.join("kars");
    std::fs::copy(kars(), &exe).unwrap_or_else(|e| unreachable!("{e}"));
    // a stand-in KaSim: its arguments, one per line, and exit status 3
    let tool = d.join("KaSim");
    std::fs::write(&tool, "#!/bin/sh\nfor a in \"$@\"; do echo \"[$a]\"; done\nexit 3\n").unwrap_or_else(|e| unreachable!("{e}"));
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| unreachable!("{e}"));
    let o = run(&exe, &["kasim", "-i", "a b.ka", "--version"]);
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(out(&o), "[-i]\n[a b.ka]\n[--version]\n");
    // the help shows where it is
    let h = out(&run(&exe, &[]));
    assert!(h.contains(&tool.canonicalize().unwrap_or(tool).display().to_string()), "{h}");
    let _ = std::fs::remove_dir_all(&d);
}
