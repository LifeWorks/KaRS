#!/bin/bash
# part C1: integration (simulation tools; every tool in Rust), kasa cli, kade compare, upstream .ref check
. "$(dirname "$0")/env.sh"; mkdir -p $V; cd $R
JOBS=16 TIMEOUT=600 timeout 900 dev/oracle/integration_compare.sh $O $B $V/integ simulation compiler boolean_parameters cflows trace_analysis kade kasa_preprocessing > $V/integ.log 2>&1; echo "integration exit $?"; tail -1 $V/integ.log
JOBS=16 TIMEOUT=600 timeout 900 env RUST_TOOLS="KaSim KaStor KaSa KaDE KaSaIncremental" KASA_KINDS="$KK" dev/oracle/integration_compare.sh $O $B $V/integ-kade simulation compiler boolean_parameters cflows trace_analysis kade $KK incremental > $V/integ-kade.log 2>&1; echo "integration with Rust KaSim+KaStor+KaSa+KaDE exit $?"; tail -1 $V/integ-kade.log
timeout 600 dev/oracle/kasa_cli_compare.sh $O $B $V/kasa-cli > $V/kasa-cli.log 2>&1; echo "kasa cli exit $?"; tail -1 $V/kasa-cli.log
# KaSaIncremental: the upstream incremental tests and random enable/disable scripts (17e, uncommitted)
timeout 900 python3 -I dev/oracle/kasa_incremental_compare.py --out $V/kasa-incr --rust $B/KaSaIncremental --jobs 46 > $V/kasa-incr.log 2>&1; echo "kasa incremental exit $?"; tail -1 $V/kasa-incr.log
timeout 1500 python3 -I dev/oracle/kade_compare.py --out $V/kade-compare --ocaml $O/KaDE --rust $B/KaDE --jobs 46 --timeout 120 --sources integration,cli,fuzz --fuzz 9810000:300 > $V/kade-compare.log 2>&1; echo "kade compare exit $?"; tail -12 $V/kade-compare.log | grep -v "^known diff UB"
env -u KNOWN_DIFFS_PATCHED_BIN JOBS=16 timeout 900 dev/oracle/integration_compare.sh $O $O $V/integ-upstream-ref simulation compiler boolean_parameters cflows trace_analysis kade $KK incremental > $V/integ-upstream-ref.log 2>&1; echo "upstream .ref check (unpatched OCaml) exit $? REF-OCAML-FAILS files $(grep -c '^REF-OCAML-FAILS' $V/integ-upstream-ref/summary.txt)"; tail -1 $V/integ-upstream-ref.log
stray c1
echo "== 17b part C1 done"
