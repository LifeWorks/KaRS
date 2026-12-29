# Performance and memory

KaRS's tools are faster than the OCaml tools of KappaTools on every case
measured, and use less memory on all cases but two. Every speed-up keeps the
output byte-identical: the random draws, the events and every float are
unchanged.

The release build uses fat LTO and one codegen unit (`rust/Cargo.toml`),
which makes simulations 9–21% faster; the `dist` profile of the release
archives is the same code with the debug information stripped, and runs at
the same speed ([rust/README.md](../../rust/README.md#building-from-source)).

The final measurement, of every tool, is the table below; the earlier
measurements of each tool are summarised first. The phases and commits
named here are those of the rewrite's plan,
[docs/rust-rewrite/PLAN.md](../rust-rewrite/PLAN.md).

- **KaSim** (Phase 6c; PLAN.md §11, "6c: performance"). The benchmark
  covers the `examples/large` models, the slowest other examples, and
  three fuzz cases (`dev/bench/bench.sh`, cases in `dev/bench/cases.txt`).
  Rust takes 0.28–0.64 of OCaml's wall time, about half on most models.
  Its peak memory is 0.12–0.90 of OCaml's. For example, `big` takes
  3.7 s and 407 MB, against 6.6 s and 759 MB for OCaml. On the three
  fuzz cases where OCaml needed 11–13 GB, Rust needs 0.26 GB. The main
  changes:
  - rule instances are kept as indices and built only when a rule is
    applied;
  - the parsers no longer build lists in quadratic time;
  - the persistent maps and site-graph tables are more compact;
  - the global allocator is mimalloc, set up to return freed memory at
    once;
  - FxHash is used for lookup-only tables;
  - the release build uses fat LTO.

  All tool binaries now use mimalloc.
- **KaStor, KaSa, KaDE and the agents** were benchmarked when they were
  ported (PLAN.md, Phases 7–10).
  - KaStor is 1.1–2.4 times faster than OCaml on every trace.
  - KaDE takes 0.08–0.81 of OCaml's time.
  - The switchman stack is faster than OCaml's.
- **Memory redesign** (after Phase 10; commits `f390e36c0`, `6f93cb5e4`,
  `c10451f8c` and `a65845e35`). The parser and AST originally made KaSa,
  KaDE and KaMoHa use more memory than OCaml on large models. The
  redesign removes whole-model deep copies, streams the AST JSON output,
  and shrinks `Port`, `Site`, `Loc` and `Rule`.
- **Final measurement** (S4), re-measured after the upstream sync
  (17g, ef4540b87): every tool, Rust at ce6c83265 (upstream `9eab3046a`)
  against the patched 9eab3046a OCaml tools (`runs/17/g/patched-17g`), on
  one idle node taken whole (n051, 64 cores), serially, sides
  interleaved, 3–5 runs per side; median wall time and median peak RSS.
  Script, raw data: `/data/fengs/kappa-hpc/runs/17/g/s4/` (`s4.sh`, PBS
  377700; agent rows `s4c.sh`, `s4d.sh`, PBS 377783, 377785).

  | Case | OCaml s | Rust s | OCaml MB | Rust MB |
  |---|---|---|---|---|
  | KaSa `n_phos_sites_9 -syntax 3`, no reachability | 52.82 | 27.65 | 3406.1 | 2643.5 |
  | KaSa `n_phos_sites_10 -syntax 3`, no reachability | 295.23 | 149.84 | 16827.6 | 12728.3 |
  | KaSa `big_1 -syntax 3`, no reachability | 2.29 | 2.03 | 412.6 | 371.1 |
  | KaSa reachability, TGF_21 | 0.64 | 0.38 | 89.4 | 81.0 |
  | KaSa `--compute-symmetries`, TGF_21 | 0.27 | 0.09 | 23.0 | 23.0 |
  | KaSa `--compute-symmetries`, machine | 0.22 | 0.11 | 20.0 | 18.0 |
  | KaDE `n_phos_sites_10` | 33.04 | 2.10 | 301.0 | 105.1 |
  | KaDE `n_phos_sites_10 --with-symmetries Backward` | 30.04 | 19.25 | 2576.3 | 2014.9 |
  | KaSim `big`, 200k events | 6.75 | 3.17 | 750.1 | 352.5 |
  | KaSim `minikai`, 1M events | 34.70 | 20.71 | 11.7 | 6.0 |
  | KaSim `toy_Wnt`, 400k events | 15.75 | 8.82 | 121.8 | 9.0 |
  | KaSim `egfr_net`, 40k events | 13.30 | 5.87 | 685.0 | 463.0 |
  | KaSim `tgf_21`, 200k events | 12.72 | 6.28 | 53.0 | 26.0 |
  | KaStor `--none`, link_passing_strong3 trace | 2.20 | 1.62 | 75.1 | 49.4 |
  | KaStor `--none`, link_passing_strong1 trace | 0.84 | 0.61 | 37.0 | 22.9 |
  | KaStor `--weak`, link_passing_strong3 trace | 2.61 | 1.39 | 63.9 | 51.8 |
  | KaStor `--weak`, link_passing_strong1 trace | 0.77 | 0.53 | 31.0 | 22.0 |
  | KaStor `--strong`, link_passing_strong3 trace | 2.71 | 1.47 | 66.1 | 51.9 |
  | KaStor `--strong`, link_passing_strong1 trace | 2.16 | 1.46 | 31.0 | **32.4** |
  | KaMoHa `ProjectParse`, `n_phos_sites_10` (an error answer since 9eab3046a) | 0.20 | 0.19 | 58.7 | 49.5 |
  | KaMoHa `ProjectParse`, incremental-KaSa `tgf/20180419/full.ka` | 0.04 | 0.02 | 22.0 | 6.3 |
  | KaSaAgent INIT + contact map + dead rules, `n_phos_sites_10` | 31.47 | 18.62 | 2692.6 | 1965.7 |
  | KaSimAgent session, `toy_Wnt` to 200k events | 6.70 | 3.99 | 88.9 | 9.0 |

  Rust is faster on every case, from about the same time (0.19 s against
  0.20 s, KaMoHa's error answer on `n_phos_sites_10`) to 16 times faster (KaDE `n_phos_sites_10`); KaSim
  is 1.7–2.3 times faster, KaStor 1.4–1.9 times, KaSa 1.1–3 times. Rust
  uses less memory on every case except two: KaSa `--compute-symmetries`
  on TGF_21 (equal) and KaStor `--strong` on the link_passing_strong1
  trace (+5%, in bold). The KaSimAgent row's Rust peak is bounded by the
  Python driver that is measured with it.

  What changed against the measurement at the base version (S4,
  2026-12-25, (wrap, d6796303b); Rust at c21767c1c against the unpatched
  `7f8fd869c` OCaml tools, n085; re-measured at fa24e7da9 with the same
  result, PBS 375896, `runs/11/s4b/`):
  - the two KaSa `n_phos_sites` rows measured an error exit: these are
    syntax-3 models, and KaSa ran them as syntax 4 (both sides exited
    with `Malformed_Decl` in about 0.1 s, 25–65 MB); they now run with
    `-syntax 3` and analyse the model;
  - KaSa reachability on TGF_21 takes less time on both sides (base:
    OCaml 1.33 s, Rust 0.80 s; 100.0 and 85.0 MB): upstream's KaSa
    changed (Phase 17d);
  - KaSa `--compute-symmetries` on TGF_21: Rust's peak is now equal to
    OCaml's (base: 23.0 vs 23.5 MB, +2%);
  - KaMoHa: upstream's new left-/right-hand side site check rejects
    `n_phos_sites_10` in `ProjectParse` (base: 0.78 s and 0.38 s, 273.9
    and 112.4 MB for the whole parse); the incremental-KaSa TGF model is
    the parse that is measured now; `ProjectParse` takes its `force`
    argument (17f);
  - the KaSimAgent row uses a load request rebuilt from the 9eab3046a
    AST (KaMoHa's parse of `toy_Wnt.ka`; base: 6.57 s and 4.01 s);
  - every other row is within run-to-run noise of the base table.

