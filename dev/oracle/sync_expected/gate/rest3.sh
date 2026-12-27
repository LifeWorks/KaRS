#!/bin/bash
# part C3: agent stack (agent_compare.sh, all-Rust), switchman compare
. "$(dirname "$0")/env.sh"; mkdir -p $V; cd $R
OP=$(dev/oracle/known_diffs/patched_bin.sh $O $V/obin-patched-c3)
RUST_SWITCHMAN=1 RUST_KAMOHA=1 RUST_KASA_AGENT=1 PYTHON=$PYK timeout 2100 dev/oracle/agent_compare.sh $O $B $V/ag-rust > $V/ag-rust.log 2>&1; echo "agent (all-Rust stack) exit $?"; tail -12 $V/ag-rust.log
timeout 600 python3 -I dev/oracle/switchman_compare.py --left $OP --right $B --out $V/switchman --recorded "$V/ag-rust/swrec/*.req" --random 700 --mutants 500 --seed 1111 --jobs 46 > $V/switchman.log 2>&1; echo "switchman compare exit $?"; tail -1 $V/switchman.log
stray c3
echo "== 17b part C3 done"
