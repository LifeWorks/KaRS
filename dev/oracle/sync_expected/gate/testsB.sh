#!/bin/bash
# part B2: the oracle_influence test binary alone
. "$(dirname "$0")/env.sh"; mkdir -p $V/t
export KAPPA_KASA_OUT=$V/kasa-influence-out
: > $V/t/status-influence
IFS=$'\t' read -r exe dir name < <(awk -F'\t' '$3=="oracle_influence"' $V/testbins.tsv)
( cd $dir && timeout 3300 $exe > $V/t/$(basename $exe).log 2>&1; echo "$? $(basename $exe) $name" >> $V/t/status-influence )
cat $V/t/status-influence; grep -E "^test result" $V/t/$(basename $exe).log
