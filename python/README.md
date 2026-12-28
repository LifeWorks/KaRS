# pyKaRS: KaRS from Python

pyKaRS (`pip install pykars`, `import kars`) is the Python client of
[KaRS](https://github.com/LifeWorks/KaRS), the Kappa tools (KaSim, KaSa,
KaStor, KaDE, ...) rewritten in Rust. It is kappy, the Python client of the
[Kappa tools](https://kappalanguage.org), under its own name: the API is
kappy's, and the platform wheels bundle the Rust agents (KappaSwitchman,
KaMoHa, KaSimAgent, KaSaAgent), so `KappaStd()` works without any other
installation on Linux and macOS.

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

## Coming from kappy

- `pip install pykars` and `import kars` in place of `import kappy`
  (or `import kars as kappy`): the classes, functions and their arguments
  are the same.
- pyKaRS and the official `kappy` can be installed in the same environment:
  they share no module and no file.
- The bin directory: `KappaStd(kappa_bin_path=...)` as in kappy, or the
  environment variable `KARS_DIR` (agents in `$KARS_DIR/bin`); kappy's
  `KAPPY_DIR` is still read when `KARS_DIR` is not set. Without either,
  the agents bundled in the wheel (`kars/bin`) come first.
- Windows: the wheel has no KappaSwitchman (it is Unix only), so
  `KappaStd` needs Linux or macOS; the rest (snapshots, `KappaComplex`)
  works everywhere.

Building and testing a wheel: `dev/pykars/build-wheel.sh` and
`dev/pykars/test-wheel.sh` (rust/README.md, "pyKaRS").
