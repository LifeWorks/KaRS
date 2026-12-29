# pyKaRS: KaRS from Python

pyKaRS (`pip install pykars`, `import kars`) is the Python client of
[KaRS](https://github.com/LifeWorks/KaRS), the Kappa tools (KaSim, KaSa,
KaStor, KaDE, ...) rewritten in Rust, with the same outputs as the OCaml
tools. It is `kappy`, the Python client of the
[Kappa tools](https://kappalanguage.org), under its own name: the API is
kappy's, and the platform wheels bundle the Rust agents (`KappaSwitchman`,
`KaMoHa`, `KaSimAgent`, `KaSaAgent`), so `KappaStd()` works without any
other installation.

## Install

```sh
pip install pykars
```

pyKaRS needs Python 3.8 or later and has no Python dependency.

| Platform | Wheel |
|---|---|
| Linux x86_64 and aarch64 (glibc 2.17 or later) | `manylinux2014` wheels with the four agents |
| Windows x86_64 | a wheel with `KaMoHa`, `KaSimAgent` and `KaSaAgent`, **without `KappaSwitchman`** (it does not exist on Windows), so `KappaStd` raises `KappaError`; the rest of the package (`KappaComplex`, `KappaSnapshot`, ...) works |
| macOS arm64 (11+) and x86_64 (10.12+) | platform wheels with the four agents when the release has them; otherwise the pure wheel |
| anything else | the pure wheel: the Python code only |

With the pure wheel, `KappaStd` needs the KaRS agents from elsewhere: a
[release archive](https://github.com/LifeWorks/KaRS/releases) or a build
from source (`cargo build --release` in `rust/`). Put their directory on
`PATH`, set `KARS_DIR` (agents in `$KARS_DIR/bin`), or pass it as
`KappaStd(kappa_bin_path=DIR)`.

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

The API is kappy's: see the
[kappy documentation](https://kasim.readthedocs.io/en/latest/kappy.html)
and read `kars` for `kappy`.

## Coming from kappy

- `pip install pykars` and `import kars` in place of `import kappy`
  (or `import kars as kappy`): the classes, functions and their arguments
  are the same.
- pyKaRS and the official `kappy` can be installed in the same environment:
  they share no module and no file, and each uses its own agents (kappy the
  OCaml ones, pyKaRS the Rust ones).
- The bin directory: `KappaStd(kappa_bin_path=...)` as in kappy, or the
  environment variable `KARS_DIR` (agents in `$KARS_DIR/bin`); kappy's
  `KAPPY_DIR` is still read when `KARS_DIR` is not set, so set `KARS_DIR`
  if `KAPPY_DIR` points at OCaml binaries. Without either, the agents
  bundled in the wheel come first.

## Links

- KaRS: https://github.com/LifeWorks/KaRS
- pyKaRS documentation (where the agents are found, wheels, versions):
  https://github.com/LifeWorks/KaRS/blob/main/docs/kars/python.md
- Differences from the OCaml tools:
  https://github.com/LifeWorks/KaRS/blob/main/docs/kars/compatibility.md
- Changelog: https://github.com/LifeWorks/KaRS/blob/main/docs/kars/CHANGELOG.md
- Issues: https://github.com/LifeWorks/KaRS/issues
- The Kappa language: https://kappalanguage.org
- Upstream KappaTools and kappy: https://github.com/Kappa-Dev/KappaTools

pyKaRS is distributed under the GNU Lesser General Public License version 3,
as KappaTools.
