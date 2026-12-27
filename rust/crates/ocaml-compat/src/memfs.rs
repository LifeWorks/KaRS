//! A file system in memory, for the browser build of the GUI
//! (docs/rust-rewrite/GUI.md, step 15e): `wasm32-unknown-unknown` has no
//! files, and KaStor writes its story files (`Kappa_files`) before the GUI
//! reads them back. On `wasm32`, `kappa-logging`'s output channels and
//! `kappa-params`' `Kappa_files` directories use it instead of `std::fs`;
//! the native tools never do (it is compiled everywhere so that it is
//! tested natively).
//!
//! Single-threaded (thread-local), like the OCaml programs: each thread
//! (each Web Worker) has its own. Paths are strings, compared as given
//! (no normalisation beyond trailing slashes of directories).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Fs {
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
}

thread_local! {
    static FS: RefCell<Fs> = RefCell::new(Fs::default());
}

fn dir_key(d: &str) -> String {
    let t = d.trim_end_matches('/');
    if t.is_empty() && d.starts_with('/') {
        "/".to_string()
    } else {
        t.to_string()
    }
}

/// Whether `p` is a file or a directory
pub fn exists(p: &str) -> bool {
    FS.with(|fs| {
        let fs = fs.borrow();
        fs.files.contains_key(p) || fs.dirs.contains(&dir_key(p)) || matches!(dir_key(p).as_str(), "" | "." | "/")
    })
}

/// Whether `p` is a directory (`""`, `"."` and `"/"` always are)
pub fn is_dir(p: &str) -> bool {
    let k = dir_key(p);
    matches!(k.as_str(), "" | "." | "/") || FS.with(|fs| fs.borrow().dirs.contains(&k))
}

/// `mkdir -p d`
pub fn mkdir_p(d: &str) {
    let k = dir_key(d);
    FS.with(|fs| {
        let mut fs = fs.borrow_mut();
        let mut acc = String::new();
        for part in k.split('/').filter(|p| !p.is_empty()) {
            if !acc.is_empty() || k.starts_with('/') {
                acc.push('/');
            }
            acc.push_str(part);
            fs.dirs.insert(acc.clone());
        }
    })
}

/// How [`open`] treats an existing or missing file (`open(2)`'s flags)
#[derive(Debug, Clone, Copy, Default)]
pub struct Flags {
    pub append: bool,
    pub create: bool,
    pub truncate: bool,
    pub exclusive: bool,
}

/// Opens `p` for writing: `Err` (an `errno` value: `ENOENT` 2, `EEXIST`
/// 17, `EISDIR` 21) as `open(2)` would fail
pub fn open(p: &str, flags: Flags) -> Result<(), i32> {
    FS.with(|fs| {
        let mut fs = fs.borrow_mut();
        if fs.dirs.contains(&dir_key(p)) {
            return Err(21);
        }
        match fs.files.get_mut(p) {
            Some(_) if flags.create && flags.exclusive => Err(17),
            Some(f) => {
                if flags.truncate && !flags.append {
                    f.clear();
                }
                Ok(())
            }
            None if flags.create => {
                fs.files.insert(p.to_string(), Vec::new());
                Ok(())
            }
            None => Err(2),
        }
    })
}

/// Appends `b` to the file `p` (created if missing)
pub fn append(p: &str, b: &[u8]) {
    FS.with(|fs| fs.borrow_mut().files.entry(p.to_string()).or_default().extend_from_slice(b))
}

/// The contents of the file `p`
pub fn read(p: &str) -> Option<Vec<u8>> {
    FS.with(|fs| fs.borrow().files.get(p).cloned())
}

/// The files directly in the directory `d`: (name, contents)
pub fn read_dir(d: &str) -> Vec<(String, Vec<u8>)> {
    let prefix = format!("{}/", dir_key(d));
    FS.with(|fs| {
        fs.borrow()
            .files
            .iter()
            .filter_map(|(k, v)| {
                let rest = k.strip_prefix(&prefix)?;
                (!rest.contains('/')).then(|| (rest.to_string(), v.clone()))
            })
            .collect()
    })
}

/// `rm -r d`
pub fn remove_dir_all(d: &str) {
    let k = dir_key(d);
    let prefix = format!("{k}/");
    FS.with(|fs| {
        let mut fs = fs.borrow_mut();
        fs.files.retain(|p, _| !p.starts_with(&prefix));
        fs.dirs.retain(|p| *p != k && !p.starts_with(&prefix));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_dirs() {
        assert!(!exists("/s/a/x.dot"));
        mkdir_p("/s/a");
        assert!(is_dir("/s") && is_dir("/s/a/") && !is_dir("/s/b"));
        assert_eq!(open("/s/a/x.dot", Flags { create: true, exclusive: true, ..Flags::default() }), Ok(()));
        assert_eq!(open("/s/a/x.dot", Flags { create: true, exclusive: true, ..Flags::default() }), Err(17));
        assert_eq!(open("/s/a/y.dot", Flags::default()), Err(2));
        assert_eq!(open("/s/a", Flags { create: true, ..Flags::default() }), Err(21));
        append("/s/a/x.dot", b"ab");
        append("/s/a/x.dot", b"c");
        assert_eq!(read("/s/a/x.dot").as_deref(), Some(&b"abc"[..]));
        assert_eq!(open("/s/a/x.dot", Flags { create: true, truncate: true, ..Flags::default() }), Ok(()));
        assert_eq!(read("/s/a/x.dot").as_deref(), Some(&b""[..]));
        append("/s/a/b/z", b"z");
        append("/s/a/w", b"w");
        let names: Vec<String> = read_dir("/s/a").into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["w", "x.dot"]);
        remove_dir_all("/s/a");
        assert!(!exists("/s/a") && !exists("/s/a/w") && is_dir("/s"));
    }
}
