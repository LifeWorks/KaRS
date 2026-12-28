//! `kars`, the entry point of KaRS, the Kappa tools in Rust (Phase 18 of
//! docs/rust-rewrite/PLAN.md).
//!
//! ```text
//! kars                     the version and the tools, with where each is
//! kars --help | -h         the same
//! kars --version | -V      the version
//! kars TOOL [ARGS...]      runs TOOL ARGS... (TOOL: KaSim, KaSa, ...)
//! ```
//!
//! The tools are the binaries of the release archive (KaSim, KaSa, ...);
//! `kars` looks for TOOL in its own directory only, so that `kars KaSim`
//! always runs the KaSim of the same build. TOOL is matched without regard
//! to case (`kars kasim`). The tools themselves keep their names and their
//! output (the command line of the OCaml tools); `kars` adds nothing to
//! them: the tool gets ARGS as they are, and its exit status is kars's.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The version, as the tools' `--version` print it (`git describe`, or
/// `KAPPA_VERSION` at build time; build.rs)
pub const VERSION: &str = env!("KAPPA_VERSION_STRING");

/// The tools `kars TOOL` runs, with what each does
pub const TOOLS: &[(&str, &str)] = &[
    ("KaSim", "the simulator"),
    ("KaSa", "the static analyser"),
    ("KaStor", "stories (causal analysis) from KaSim traces"),
    ("KaDE", "ODE generation"),
    ("KaSaIncremental", "the incremental static analyser"),
    ("KaMoHa", "the model handler agent"),
    ("KaSimAgent", "the simulator agent"),
    ("KaSaAgent", "the static analyser agent"),
    ("KappaSwitchman", "the agents' switchman (Linux and macOS)"),
];

/// What `kars ARGS` does
#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    /// the version and the tools (no argument, `--help`, `-h`)
    Help,
    /// the version (`--version`, `-V`)
    Version,
    /// run a tool (its canonical name) with the rest of the arguments
    Run(&'static str, Vec<OsString>),
    /// an argument that is neither an option above nor a tool
    Unknown(OsString),
}

/// The canonical name of a tool (`kasim` -> `KaSim`), if it is one
pub fn tool_name(name: &str) -> Option<&'static str> {
    TOOLS.iter().map(|(t, _)| *t).find(|t| t.eq_ignore_ascii_case(name))
}

/// The command of `kars` with these arguments (without argv\[0\])
pub fn parse<I: IntoIterator<Item = OsString>>(args: I) -> Command {
    let mut args = args.into_iter();
    let Some(first) = args.next() else { return Command::Help };
    match first.to_str() {
        Some("--help" | "-h" | "help") => Command::Help,
        Some("--version" | "-V" | "version") => Command::Version,
        Some(s) => match tool_name(s) {
            Some(t) => Command::Run(t, args.collect()),
            None => Command::Unknown(first),
        },
        None => Command::Unknown(first),
    }
}

/// The file name of a tool's binary on this platform
pub fn exe_name(tool: &str) -> String {
    format!("{tool}{}", std::env::consts::EXE_SUFFIX)
}

/// The path of a tool's binary in `dir`, if it is there
pub fn find_tool(dir: &Path, tool: &str) -> Option<PathBuf> {
    let p = dir.join(exe_name(tool));
    p.is_file().then_some(p)
}

/// The text of `kars --help`: the version, the usage and the tools, each
/// with its path in `dir` or "(not found)"
pub fn help(dir: Option<&Path>) -> String {
    let mut s = format!("KaRS {VERSION}: the Kappa tools in Rust\n\n");
    s.push_str("usage: kars TOOL [ARGS...]    run TOOL (from the directory of kars)\n");
    s.push_str("       kars --version         the version\n\n");
    s.push_str("tools:\n");
    for (t, what) in TOOLS {
        let at = match dir.and_then(|d| find_tool(d, t)) {
            Some(p) => p.display().to_string(),
            None => "(not found)".to_string(),
        };
        s.push_str(&format!("  {t:<16} {what}\n  {:<16} {at}\n", ""));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_commands() {
        assert_eq!(parse(args(&[])), Command::Help);
        assert_eq!(parse(args(&["-h"])), Command::Help);
        assert_eq!(parse(args(&["--version"])), Command::Version);
        assert_eq!(parse(args(&["kasim", "-l", "1", "m.ka"])), Command::Run("KaSim", args(&["-l", "1", "m.ka"])));
        assert_eq!(parse(args(&["KaSaIncremental"])), Command::Run("KaSaIncremental", vec![]));
        // options after the tool are the tool's
        assert_eq!(parse(args(&["KaSa", "--version"])), Command::Run("KaSa", args(&["--version"])));
        assert_eq!(parse(args(&["KaFoo"])), Command::Unknown("KaFoo".into()));
    }

    #[test]
    fn tool_names() {
        assert_eq!(tool_name("KASTOR"), Some("KaStor"));
        assert_eq!(tool_name("kade"), Some("KaDE"));
        assert_eq!(tool_name("Ka"), None);
    }

    #[test]
    fn help_lists_every_tool() {
        let h = help(None);
        assert!(h.starts_with(&format!("KaRS {VERSION}")));
        for (t, _) in TOOLS {
            assert!(h.contains(t), "{t}");
        }
        assert_eq!(h.matches("(not found)").count(), TOOLS.len());
    }
}
