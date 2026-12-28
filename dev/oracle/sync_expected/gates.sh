#!/bin/bash
# Run the sync gate on the PBS cluster and report expected / unexpected
# differences against the lists of this directory (check.py; UPSTREAM_SYNC.md,
# "Expected differences (17b)").
#
#   SYNC_V=OUT KNOWN_DIFFS_PATCHED_BIN=PATCHED/bin [CARGO_TARGET_DIR=...] \
#   [KARS_PYTHON=...] [SYNC_HOSTS="h1 h2 h3 h4 h5 h6"] dev/oracle/sync_expected/gates.sh
#
# Part A (gate/build.sh: release build, clippy, test executables) runs first
# (8 cores, blocking); then B1 testsA, B2 testsB (oracle_influence), C1 rest1
# (integration, kasa cli, kade, upstream .ref), C2 rest2 (kasa agent,
# lockstep against a reference re-recorded with the patched OCaml KaSim,
# kamoha, agents cli) and C3 rest3 (agent stack, switchman) at the same time,
# each under 1 h. SYNC_HOSTS pins the six jobs (-H) in that order. Then
# check.py SYNC_V prints the per-harness counts; exit status: check.py's.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); R=$(cd "$HERE/../../.." && pwd)
: "${SYNC_V:?}" "${KNOWN_DIFFS_PATCHED_BIN:?}"; export SYNC_V KNOWN_DIFFS_PATCHED_BIN
[ -n "${CARGO_TARGET_DIR:-}" ] && export CARGO_TARGET_DIR
[ -n "${KAPPY_PYTHON:-}" ] && export KAPPY_PYTHON
[ -n "${KARS_PYTHON:-}" ] && export KARS_PYTHON
mkdir -p "$SYNC_V"; read -r -a H <<< "${SYNC_HOSTS:-}"
Q=$R/dev/hpc/qrun.sh
h() { [ -n "${H[$1]:-}" ] && echo "-H ${H[$1]}"; }
# qrun.sh does not pass the environment to the job: the settings go on the
# command line (17c, uncommitted)
E=(env "SYNC_V=$SYNC_V" "KNOWN_DIFFS_PATCHED_BIN=$KNOWN_DIFFS_PATCHED_BIN")
[ -n "${CARGO_TARGET_DIR:-}" ] && E+=("CARGO_TARGET_DIR=$CARGO_TARGET_DIR")
[ -n "${KAPPY_PYTHON:-}" ] && E+=("KAPPY_PYTHON=$KAPPY_PYTHON")
[ -n "${KARS_PYTHON:-}" ] && E+=("KARS_PYTHON=$KARS_PYTHON")
cd "$R"
# shellcheck disable=SC2046
$Q -n 8 -m 32gb -t 00:58:00 -N sync-build $(h 0) -b -- "${E[@]}" "$HERE/gate/build.sh" || { echo "part A failed"; exit 2; }
ids=()
for p in "testsA 48 128gb 1" "testsB 16 64gb 2" "rest1 48 128gb 3" "rest2 48 128gb 4" "rest3 48 128gb 5"; do
  set -- $p
  # shellcheck disable=SC2046
  ids+=("$($Q -n "$2" -m "$3" -t 00:58:00 -N "sync-$1" $(h "$4") -- "${E[@]}" "$HERE/gate/$1.sh" | awk '{print $1}')")
done
echo "jobs: ${ids[*]}"
while :; do
  left=0
  for j in "${ids[@]}"; do qstat "$j" > /dev/null 2>&1 && left=1; done
  [ $left = 0 ] && break; sleep 30
done
python3 -I "$HERE/check.py" "$SYNC_V"
