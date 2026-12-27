#!/bin/bash
# part A: build, clippy, compile tests (8 cores), list the test executables
. "$(dirname "$0")/env.sh"; mkdir -p $V; cd $R/rust
( cd $R && git status --porcelain | sort > $V/status-before.txt )
echo "tree: $(git rev-parse --short HEAD) dirty $(git status --porcelain | wc -l)"
timeout 2400 cargo build --offline --release -j 8 > $V/build.log 2>&1; echo "release build exit $?"
timeout 1200 cargo clippy --offline --release --all-targets -j 8 > $V/clippy.log 2>&1; echo "clippy exit $? warnings=$(grep -c '^warning' $V/clippy.log)"
timeout 1500 cargo test --offline --release -j 8 --no-run --message-format=json > $V/tests.json 2> $V/tests-build.log; echo "test build exit $?"
python3 - $V <<'PY'
import json,sys,os
V=sys.argv[1]; out=open(V+'/testbins.tsv','w')
for l in open(V+'/tests.json'):
    try: m=json.loads(l)
    except: continue
    if m.get('reason')=='compiler-artifact' and m.get('executable') and m['profile'].get('test'):
        out.write(m['executable']+'\t'+os.path.dirname(m['manifest_path'])+'\t'+m['target']['name']+'\n')
PY
wc -l < $V/testbins.tsv
