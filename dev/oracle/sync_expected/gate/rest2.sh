#!/bin/bash
# part C2: kasa agent, lockstep (reference re-recorded with the new patched KaSim), kamoha, agents cli
. "$(dirname "$0")/env.sh"; mkdir -p $V; cd $R
OP=$(dev/oracle/known_diffs/patched_bin.sh $O $V/obin-patched-c2)
JOBS=46 timeout 900 dev/oracle/kasa_agent_compare.sh $O $B $V/kasa-agent 4 9610000:200 > $V/kasa-agent.log 2>&1; echo "kasa agent exit $?"; tail -6 $V/kasa-agent.log
KAPPABIN_FALLBACK=$O timeout 600 dev/oracle/lockstep_suite.sh "$KNOWN_DIFFS_PATCHED_BIN/" $V/ls-ref 100 > $V/ls-ref.log 2>&1; echo "lockstep reference (new patched OCaml) exit $?"
KAPPABIN_FALLBACK=$O timeout 600 dev/oracle/lockstep_suite.sh "$B/" $V/ls 100 > $V/ls.log 2>&1; echo "lockstep suite exit $?"
"$(dirname "$0")/lsc.sh" $V/ls-ref $V/ls > $V/lsc.log 2>&1; echo "lockstep compare exit $? OK=$(grep -c '^OK' $V/lsc.log)"; grep -v '^OK' $V/lsc.log | head
timeout 900 python3 -I dev/oracle/kamoha_compare.py --ocaml $OP/KaMoHa --rust $B/KaMoHa --out $V/kamoha --random 2000 --mutants 1500 --seed 1111 --jobs 46 > $V/kamoha.log 2>&1; echo "kamoha compare exit $?"; tail -1 $V/kamoha.log
timeout 600 python3 -I dev/oracle/agents_cli_compare.py $OP $B $V/agents-cli > $V/agents-cli.log 2>&1; echo "agents cli exit $?"; tail -1 $V/agents-cli.log
stray c2
echo "== 17b part C2 done"
