//! `kars`: the entry point of KaRS (src/lib.rs)

use std::path::PathBuf;
use std::process::ExitCode;

use kars::{find_tool, help, parse, Command, VERSION};

/// The directory of this binary (symbolic links resolved)
fn own_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    exe.parent().map(PathBuf::from)
}

fn main() -> ExitCode {
    let dir = own_dir();
    match parse(std::env::args_os().skip(1)) {
        Command::Help => {
            print!("{}", help(dir.as_deref()));
            ExitCode::SUCCESS
        }
        Command::Version => {
            println!("kars {VERSION}");
            ExitCode::SUCCESS
        }
        Command::Unknown(a) => {
            eprintln!("kars: {} is not a tool (kars --help lists them)", a.to_string_lossy());
            ExitCode::from(2)
        }
        Command::Run(tool, args) => {
            let Some(path) = dir.as_deref().and_then(|d| find_tool(d, tool)) else {
                let at = dir.map(|d| d.display().to_string()).unwrap_or_else(|| "?".into());
                eprintln!("kars: {tool} not found next to kars (in {at})");
                return ExitCode::from(127);
            };
            run(&path, &args)
        }
    }
}

/// Unix: the tool replaces this process (same pid, signals and exit
/// status as when started directly)
#[cfg(unix)]
fn run(path: &std::path::Path, args: &[std::ffi::OsString]) -> ExitCode {
    use std::os::unix::process::CommandExt;
    let e = std::process::Command::new(path).args(args).exec();
    eprintln!("kars: cannot run {}: {e}", path.display());
    ExitCode::from(126)
}

/// Elsewhere: the tool as a child process, its exit status as ours
#[cfg(not(unix))]
fn run(path: &std::path::Path, args: &[std::ffi::OsString]) -> ExitCode {
    match std::process::Command::new(path).args(args).status() {
        Ok(st) => match st.code() {
            Some(c) => ExitCode::from(u8::try_from(c & 0xff).unwrap_or(1)),
            None => ExitCode::FAILURE,
        },
        Err(e) => {
            eprintln!("kars: cannot run {}: {e}", path.display());
            ExitCode::from(126)
        }
    }
}
