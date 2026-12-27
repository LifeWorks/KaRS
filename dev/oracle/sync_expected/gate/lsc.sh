#!/bin/sh
# lockstep_compare.sh with the trace-diff of $CARGO_TARGET_DIR (the script's own path is rust/target/release): lsc.sh REF CAND
. "$(dirname "$0")/env.sh"
TD=$B/trace-diff; fail=0
for ref in "$1"/*.jsonl; do
  name=$(basename "$ref"); cand="$2/$name"
  if [ ! -f "$cand" ]; then echo "MISSING  $name"; fail=1; continue; fi
  if out=$("$TD" "$ref" "$cand"); then echo "OK       $name"; else echo "DIVERGED $name"; echo "$out" | sed 's/^/         /'; fail=1; fi
done
for cand in "$2"/*.jsonl; do [ -f "$1/$(basename "$cand")" ] || { echo "EXTRA    $(basename "$cand")"; fail=1; }; done
exit $fail
