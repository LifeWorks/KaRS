#!/bin/bash
# part B1: every test binary but oracle_influence, 8 at a time (copy of runs/11/ub155 testsA.sh on the merged tree)
. "$(dirname "$0")/env.sh"; mkdir -p $V/t
run() { exe=$1 dir=$2 name=$3; b=$(basename $exe); ( cd $dir && timeout 2400 $exe > $V/t/$b.log 2>&1; echo "$? $b $name" >> $V/t/status ); }
export -f run; export V; : > $V/t/status
awk -F'\t' '$3!="oracle_influence"' $V/testbins.tsv | tr '\t' '\n' | xargs -d '\n' -n 3 -P 8 bash -c 'run "$0" "$1" "$2"'
awk '$1!=0' $V/t/status | head -40; echo "binaries $(wc -l < $V/t/status) nonzero $(awk '$1!=0' $V/t/status | wc -l)"
cat $V/t/*.log | grep -E "^test result" | awk '{p+=$4; f+=$6} END {print "tests passed", p, "failed", f}'
FR=$(awk -F'\t' '$3=="fuzz_regressions"{print $1"\t"$2}' $V/testbins.tsv | head -1)
NB=$((3 * ${JOBS:-8})); BUSY=(); for i in $(seq 1 $NB); do ( while :; do :; done ) & BUSY+=($!); done
mkdir -p $V/fr20; : > $V/fr20/status
( cd "$(echo "$FR" | cut -f2)" && for i in $(seq 1 20); do timeout 300 $(echo "$FR" | cut -f1) --nocapture > $V/fr20/$i.log 2>&1; echo "$? run $i" >> $V/fr20/status; done )
kill "${BUSY[@]}" 2>/dev/null
echo "fuzz_regressions x20 under load: $(grep -c "^0 " $V/fr20/status)/20 passed"
