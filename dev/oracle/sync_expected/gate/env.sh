# Settings of the sync gate (dev/oracle/sync_expected/gate/*.sh), from the environment:
#   SYNC_V                 output directory of the run (required)
#   CARGO_TARGET_DIR       the Rust build directory (default: rust/target of this tree)
#   KNOWN_DIFFS_PATCHED_BIN  the patched oracle of this tree (build_patched.sh OUT/bin; required)
#   KARS_PYTHON            a Python with pytest for python/tests (agent_compare.sh);
#                          KAPPY_PYTHON, its name before Phase 18, when it is unset
R=$(cd "$(dirname "$0")/../../../.." && pwd)
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$R/rust/target}
O=$R/_build/install/default/bin          # the unpatched OCaml of this tree (the new upstream)
B=$CARGO_TARGET_DIR/release              # the Rust tools
: "${KNOWN_DIFFS_PATCHED_BIN:?set KNOWN_DIFFS_PATCHED_BIN (build_patched.sh OUT/bin)}"; export KNOWN_DIFFS_PATCHED_BIN
V=${SYNC_V:?set SYNC_V (output directory)}
PYK=${KARS_PYTHON:-${KAPPY_PYTHON:-python3}}
KK="kasa_preprocessing kasa_filenames influence_map reachability_analysis scc cycle_detection CMSB_paper symmetries"
stray() { ( cd $R && git status --porcelain | sort > $V/status-$1.txt; comm -13 $V/status-before.txt $V/status-$1.txt | grep -E '^\?\?|output/|profiling.html'; echo "stray check done" ); }
