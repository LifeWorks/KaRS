# Development records of the rewrite

These files are the records of KaRS's rewrite of KappaTools in Rust: the
plan and its progress log, the test strategy and gates, and the logs of
deviations and upstream bugs. They keep the names of their time ("the Rust
port", kappy). User documentation is in [docs/kars/](../kars/README.md);
the developer reference is [rust/README.md](../../rust/README.md).

| File | Contents |
|---|---|
| [PLAN.md](PLAN.md) | the plan of the rewrite, its phases (0–18) and the full progress log |
| [TESTING.md](TESTING.md) | the gate suite, golden files, running the gates on the cluster, the upstream-fix workflow |
| [ORACLE.md](ORACLE.md) | building and using the OCaml oracle and its test hooks |
| [LOCKSTEP.md](LOCKSTEP.md) | event-by-event lockstep traces of the simulators and `trace-diff` |
| [INTEGRATION.md](INTEGRATION.md) | the output and message gates of KaSim (Phase 5) |
| [FUZZ.md](FUZZ.md) | random-model differential fuzzing (`kafuzz.py`) |
| [DETERMINISM.md](DETERMINISM.md) | determinism audits: how each item of the bit-exactness contract is kept |
| [AGENT.md](AGENT.md) | interactive KaSim, the simulation agent and the agents' protocols |
| [DEVIATIONS.md](DEVIATIONS.md) | the intended behaviour differences from OCaml (DV-1 to DV-5) |
| [UPSTREAM_BUGS.md](UPSTREAM_BUGS.md) | every upstream KappaTools bug found during the rewrite, with its state |
| [UPSTREAM_ISSUES.tsv](UPSTREAM_ISSUES.tsv) | the tracking issues of the upstream bugs |
| [KNOWN_DIFFS.md](KNOWN_DIFFS.md) | how the gates accept the effect of fixed upstream bugs (patched oracle, registry) |
| [UPSTREAM_SYNC.md](UPSTREAM_SYNC.md) | how upstream KappaTools is merged and ported, and the record of each sync |
| [GUI.md](GUI.md) | the design, parity checklist, tests and phase records of the GUI (Phase 15) |
