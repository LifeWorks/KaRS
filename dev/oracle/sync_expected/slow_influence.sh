#!/bin/bash
# The slow part of the oracle_influence test (17e, uncommitted): the model sets
# of SLOW in rust/crates/kappa-kasa/tests/oracle_influence.rs (the syntax-3
# n_phos_sites_6..10 and the large incremental-KaSa benchmarks), which the
# regular gate (gate/testsB.sh) skips. Run before merging a sync phase into
# main, after a gate's part A (it reuses SYNC_V/testbins.tsv):
#
#   SYNC_V=OUT KNOWN_DIFFS_PATCHED_BIN=PATCHED/bin [CARGO_TARGET_DIR=...] \
#   [SLOW_QUEUES="maggard rose craven capybara"] [SLOW_TIMEOUT=40000] \
#   dev/oracle/sync_expected/slow_influence.sh [submit|status]
#
# submit (default): one PBS job per (slow model, variant 0..4), 2 cores,
# 96 GB, SLOW_TIMEOUT seconds (default 40000; walltime + 15 min), queues
# taken in turn from SLOW_QUEUES. Each job writes
# SYNC_V/t/slow-influence/MODEL_vV.{log,status}; status prints one line per
# job and exits 0 when every job passed, 1 when some are missing, 2 on a
# failure or timeout.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); R=$(cd "$HERE/../../.." && pwd)
: "${SYNC_V:?}" "${KNOWN_DIFFS_PATCHED_BIN:?}"
D=$SYNC_V/t/slow-influence; mkdir -p "$D"
TO=${SLOW_TIMEOUT:-40000}
SLOW=$(sed -n '/^const SLOW: &\[&str\] = &\[/,/^\];/p' "$R/rust/crates/kappa-kasa/tests/oracle_influence.rs" | grep -o '"[^"]*"' | tr -d '"')
mode=${1:-submit}
if [ "$mode" = job ]; then
  # job MODEL VARIANT (inside PBS)
  f=$2; v=$3; tag=$(echo "$f" | sed 's|^examples/benchmarks/||; s|/|_|g; s|\.ka$||')_v$v
  [ -n "${CARGO_TARGET_DIR:-}" ] && export CARGO_TARGET_DIR
  export KNOWN_DIFFS_PATCHED_BIN KAPPA_SLOW_INFLUENCE=all KAPPA_KASA_VARIANTS=$v \
    KAPPA_KASA_MODELS=$D/$tag.models KAPPA_KASA_OUT=$D/$tag.out
  printf '4\t%s\n' "$R/$f" > "$KAPPA_KASA_MODELS"
  IFS=$'\t' read -r exe dir _ < <(awk -F'\t' '$3=="oracle_influence"' "$SYNC_V/testbins.tsv")
  s=$(date +%s)
  ( cd "$dir" && timeout "$TO" "$exe" influence_vs_oracle_kasa_influence --nocapture > "$D/$tag.log" 2>&1
    echo "$? $tag $(( $(date +%s)-s ))s" > "$D/$tag.status" )
  cat "$D/$tag.status"; grep -E "^set |runs,|^FAIL" "$D/$tag.log" | head
  exit 0
fi
files=()
for s in $SLOW; do
  for f in $(cd "$R" && find examples -path "*$s" | sort); do files+=("$f"); done
done
if [ "$mode" = status ]; then
  ok=0; bad=0; miss=0
  for f in "${files[@]}"; do for v in 0 1 2 3 4; do
    tag=$(echo "$f" | sed 's|^examples/benchmarks/||; s|/|_|g; s|\.ka$||')_v$v
    if [ -f "$D/$tag.status" ]; then
      read -r c _ t < "$D/$tag.status"; echo "$tag exit $c $t"
      if [ "$c" = 0 ]; then ok=$((ok+1)); else bad=$((bad+1)); fi
    else echo "$tag missing"; miss=$((miss+1)); fi
  done; done
  echo "slow influence: passed $ok, failed $bad, missing $miss"
  [ $bad -gt 0 ] && exit 2; [ $miss -gt 0 ] && exit 1; exit 0
fi
read -r -a QS <<< "${SLOW_QUEUES:-maggard rose craven capybara}"
wall=$(( TO + 900 )); W=$(printf '%02d:%02d:00' $((wall/3600)) $(((wall%3600)/60)))
E=(env "SYNC_V=$SYNC_V" "KNOWN_DIFFS_PATCHED_BIN=$KNOWN_DIFFS_PATCHED_BIN" "SLOW_TIMEOUT=$TO")
[ -n "${CARGO_TARGET_DIR:-}" ] && E+=("CARGO_TARGET_DIR=$CARGO_TARGET_DIR")
i=0; cd "$R"
for f in "${files[@]}"; do for v in 0 1 2 3 4; do
  q=${QS[$((i % ${#QS[@]}))]}; i=$((i+1))
  "$R/dev/hpc/qrun.sh" -q "$q" -n 2 -m 96gb -t "$W" -N slowinf -- "${E[@]}" "$HERE/slow_influence.sh" job "$f" "$v"
done; done
