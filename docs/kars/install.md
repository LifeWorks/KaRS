# Installing KaRS

KaRS has four parts, which can be installed separately: the command-line
tools (with `kars` and the agents), the Python client pyKaRS, and the GUI.

## Release archives

Each release on [GitHub Releases](https://github.com/LifeWorks/KaRS/releases)
(tag `vX.Y.Z`) has these files, each with a `.sha256` file, and a
`SHA256SUMS` file for all of them:

| File | Contents |
|---|---|
| `kars-TAG-x86_64-unknown-linux-gnu.tar.gz` | the tools for Linux x86_64 (built on Ubuntu 22.04) |
| `kars-TAG-aarch64-unknown-linux-gnu.tar.gz` | the tools for Linux aarch64 (built on Ubuntu 22.04) |
| `kars-TAG-x86_64-pc-windows-msvc.zip` | the tools for Windows x86_64, without `KappaSwitchman` |
| `kars-TAG-aarch64-apple-darwin.tar.gz`, `kars-TAG-x86_64-apple-darwin.tar.gz` | the tools for macOS, when the release workflow got a macOS runner (see below) |
| `kars-gui-TAG-linux-ARCH.tar.gz`, `KaRS-TAG-ARCH.AppImage` | the GUI for Linux x86_64 and aarch64 (built on Ubuntu 22.04: glibc 2.35 or newer) |
| `kars-gui-TAG-windows-x86_64.zip` | the GUI for Windows |
| `kars-gui-TAG-macos-ARCH.zip` | the GUI for macOS (`KaRS.app`), when built |
| `kars-gui-web-TAG.zip` | the GUI as a static web site |
| `pykars-VERSION-*.whl` | the pyKaRS wheels (also on PyPI) |

A tools archive holds `KaSim`, `KaSa`, `KaStor`, `KaDE`, `KaMoHa`,
`KaSimAgent`, `KaSaAgent`, `KappaSwitchman` (not on Windows), `kars`, the
developer reference ([rust/README.md](../../rust/README.md)) as `README.md`,
and `LGPL-LICENSE`. The binaries are built with the `dist` profile (the
release build without debug information) and report the tag as their
version. Unpack the archive anywhere and keep the binaries in one
directory: `KaSim` starts `KaStor`, and `KappaSwitchman` starts the other
agents, from the directory of their own executable. Add that directory to
`PATH`, or run the tools through `kars` ([tools.md](tools.md)).

**macOS.** GitHub often gives this repository's macOS jobs no runner, so
the macOS archives, GUI packages and wheels are added to a release after
it is published, by a separate run. Until then the release notes say "Not
in this release (the build job did not run or failed): ..." with the
missing targets. If there is no macOS archive, build from source. The macOS GUI app is not signed or notarised:
open it the first time with right click > Open, or run
`xattr -dr com.apple.quarantine KaRS.app`.

## From source

Requirements:

- **Rust:** a recent stable toolchain with `cargo` (edition 2021; no
  minimum version is declared; CI and the test gates use Rust 1.100.0).
  Install it with [rustup](https://rustup.rs).
- **C compiler:** the `mimalloc` crate compiles C code (`cc` or `clang` on
  Linux and macOS, the MSVC build tools on Windows).
- **Network:** `cargo` fetches the crates.io dependencies on the first
  build (`Cargo.lock` is committed).
- **Not needed:** OCaml, opam, dune, Python or git (git only provides the
  version string).

```sh
cd rust
cargo build --release          # every tool, in rust/target/release/
cargo build --profile dist     # the same, stripped, in rust/target/dist/ (as the release archives)
```

From the repository root, add `--manifest-path rust/Cargo.toml`. Use a
release (or `dist`) build: the debug build is much slower. A full release
build takes a few minutes.

To install the tools into `~/.cargo/bin` (or `DIR/bin` with `--root DIR`),
all into the same directory, run from `rust/`:

```sh
cargo install --locked --path crates/kasim      # KaSim, KaSimAgent
cargo install --locked --path crates/kastor     # KaStor
cargo install --locked --path crates/kasa --bin KaSa --bin KaSaAgent --bin KaSaIncremental
cargo install --locked --path crates/kade       # KaDE
cargo install --locked --path crates/kamoha     # KaMoHa
cargo install --locked --path crates/switchman  # KappaSwitchman (Linux, macOS)
cargo install --locked --path crates/kars       # kars (optional entry point)
```

Set `CARGO_TARGET_DIR` to one directory to share the build between these
commands. More on the build (profiles, version string, the make/dune
equivalents): [rust/README.md](../../rust/README.md#building-from-source).

## Python: pyKaRS

```sh
pip install pykars
```

The platform wheels bundle the agents, so nothing else is needed on Linux
(x86_64, aarch64). Other platforms get the pure wheel, which needs the
tools from an archive or a source build. See [python.md](python.md).

## GUI

From a release package:

```sh
# Linux: unpack, then install for the current user (or run ./kappa-gui in place)
tar -xzf kars-gui-TAG-linux-x86_64.tar.gz && kars-gui-TAG-linux-x86_64/install.sh
# or the AppImage
chmod +x KaRS-TAG-x86_64.AppImage && ./KaRS-TAG-x86_64.AppImage model.ka
# macOS: unzip, move KaRS.app to /Applications, first start with right click > Open
# Windows: unzip, run kappa-gui.exe
```

From source (any platform):

```sh
cd rust/gui && cargo install --path app --locked     # kappa-gui in ~/.cargo/bin
```

On Linux the build needs the X11, Wayland and xkbcommon development
packages that the release workflow installs (on Debian and Ubuntu:
`libx11-dev libxcursor-dev libxrandr-dev libxi-dev libxkbcommon-dev
libxkbcommon-x11-0 libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
libwayland-dev`). See [gui.md](gui.md).
