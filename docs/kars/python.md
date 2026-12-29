# pyKaRS: KaRS from Python

pyKaRS is the Python client of KaRS: the distribution `pykars` on PyPI,
the module `kars`. It is a copy of `kappy`, the Python client of
KappaTools, under its own name: `import kars` replaces `import kappy`, and
the classes, functions and their arguments are kappy's. Its platform
wheels bundle the Rust agents (`KappaSwitchman`, `KaMoHa`, `KaSimAgent`,
`KaSaAgent`), so `KappaStd()` needs nothing else. The sources are in
[python/](../../python/README.md); its PyPI page is
[python/README.md](../../python/README.md).

## Install

```sh
pip install pykars
```

pyKaRS has no Python dependency and works with Python 3.8 or later. The
wheels are `py3-none`: the agents do not link to Python, so one wheel per
platform serves every Python version.

| Wheel | Platforms | What it holds |
|---|---|---|
| `pykars-V-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl` | Linux x86_64, glibc 2.17 or later | kars and the four agents |
| `pykars-V-py3-none-manylinux2014_aarch64.manylinux_2_17_aarch64.whl` | Linux aarch64, glibc 2.17 or later | kars and the four agents |
| `pykars-V-py3-none-win_amd64.whl` | Windows x86_64 | kars, `KaMoHa`, `KaSimAgent` and `KaSaAgent`; **no `KappaSwitchman`** |
| `pykars-V-py3-none-macosx_11_0_arm64.whl`, `pykars-V-py3-none-macosx_10_12_x86_64.whl` | macOS 11+ arm64, 10.12+ x86_64 | kars and the four agents; only when the release workflow got a macOS runner |
| `pykars-V-py3-none-any.whl` (the pure wheel) | any other platform | the Python code only |

To install a wheel file downloaded from a release, for example into a new
virtual environment, and check it:

```sh
python3 -m venv venv
venv/bin/pip install pykars-VERSION-py3-none-manylinux2014_x86_64.manylinux_2_17_x86_64.whl
venv/bin/python -c 'import kars; c = kars.KappaStd()
c.add_model_string("%agent: A(x)\n%init: 10 A()\n"); c.project_parse()
print(kars.__version__, c.analyses_contact_map())'
```

**Windows.** `KappaSwitchman` does not exist on Windows, so `KappaStd`
raises `KappaError` there; the rest of the package (`KappaComplex`,
`KappaSnapshot`, `KappaAgent`, ...) works.

**The pure wheel** (also what `pip install python/` or the sdist builds) is
what pip installs where no platform wheel fits, for example on macOS when
the release has no macOS wheels. `KappaStd` then needs the agents from
elsewhere: a KaRS release archive or `cargo build --release` in `rust/`.
Put their directory on `PATH` (pyKaRS finds the `KappaSwitchman` on
`PATH`), set `KARS_DIR`, or pass the directory:

```python
from kars import KappaStd
client = KappaStd(kappa_bin_path="/path/to/KaRS/rust/target/release")
```

## Example

```python
import kars

client = kars.KappaStd()
client.add_model_string("%agent: A(x)\n%init: 100 A()\n"
                        "'r' A(x[.]), A(x[.]) -> A(x[1]), A(x[1]) @ 0.01\n"
                        "%obs: 'AA' |A(x[_])|\n")
client.project_parse()
client.simulation_start(kars.SimulationParameter(0.1, "[T] > 10"))
client.wait_for_simulation_stop()
plot = client.simulation_plot()
client.shutdown()
```

The API reference is kappy's:
[kasim.readthedocs.io](https://kasim.readthedocs.io/en/latest/kappy.html)
(read `kars` for `kappy`). `kars.__version__` is the installed version.

## Where `KappaStd` finds the agents

First match wins (`candidate_bin_dirs()` in `python/kars/kappa_std.py`):

1. `KappaStd(kappa_bin_path=DIR)`: DIR, no search;
2. `KARS_DIR` (if set; else kappy's `KAPPY_DIR`, if set): `$KARS_DIR/bin`,
   `$KARS_DIR/_build/install/default/bin`, `$KARS_DIR/_build/default/bin`;
3. `kars/bin`, the agents bundled in the wheel;
4. a source checkout, below `KASIM_DIR` (default: the directory above
   `python/kars`; `$KASIM_DIR` if set): `bin`,
   `_build/install/default/bin`, `_build/default/bin`, `rust/target/release`;
5. the directory of a `KappaSwitchman` on `PATH`.

A directory counts if it holds `KappaSwitchman`. With none, `KappaStd()`
raises `KappaError` and lists where it looked.

If you make a bin directory by hand, **copy** `KappaSwitchman` into it; do
not symlink it: it finds the other agents next to its resolved executable.
Symlinks for the other agents are fine. `KappaStd` starts only the
switchman, which starts `KaMoHa`, `KaSimAgent` and `KaSaAgent` (never
`KaStor`, as in KappaTools). Because every agent speaks the OCaml protocol
byte for byte, mixed stacks work too, for example the OCaml switchman with
the Rust `KaSimAgent`.

## Coming from kappy

- `pip install pykars` in place of `pip install kappy`, and `import kars`
  (or `import kars as kappy`) in place of `import kappy`.
- `KARS_DIR` in place of `KAPPY_DIR` (which is still read when `KARS_DIR`
  is unset).
- pyKaRS and the official `kappy` share no module, file or entry point, so
  `pip install kappy pykars` gives both, each with its own agents (kappy's
  OCaml ones, kars's Rust ones). The one shared setting is `KAPPY_DIR`:
  set `KARS_DIR` when `KAPPY_DIR` points at OCaml binaries.
- The wheel build variables are `KARS_BIN_DIR`, `KARS_TARGET`,
  `KARS_WHEEL_PLAT` and `KARS_VERSION`; the `KAPPY_*` names of the first
  KaRS wheels (which were named `kappy`) still work.

## Version

The wheels of release `vX.Y.Z` have version `X.Y.Z` (the tag without its
`v`), and the bundled agents' `--version` prints the tag. How the version
of a local build is computed, how to build and test a wheel, and the
packaging choices: [rust/README.md](../../rust/README.md#pykars).
