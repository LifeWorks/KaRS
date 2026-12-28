#!/usr/bin/env python3
"""Expected differences while the Rust port catches up with a new upstream
(docs/rust-rewrite/UPSTREAM_SYNC.md, "Expected differences (17b)").

After an upstream merge (Phase 17), the OCaml oracle is the new upstream
while the Rust tools are still at the base version: the gates report the
upstream changes that are not ported yet. This directory lists them, per
harness, so that a gate run can tell an *expected* difference (a pending
port) from an *unexpected* one (a regression, or a new upstream bug). Each
porting step (17c-17g) removes the cases it fixes; the list must be empty
when the sync is done.

Files (one per harness; '#' comments; TAB-separated):
    HARNESS.tsv   CASE <TAB> CLASS      a case expected to differ
    counts.tsv    HARNESS <TAB> MAX <TAB> CLASS
                  for the harnesses whose case names are not stable
                  (random file names) or that only print a count: at
                  most MAX differing cases are expected
CLASS is one of the keys of CLASSES below (the 17a survey's classes and the
step that removes them).

Usage:
    check.py V                 read the outputs of a gate run (the V=
                               directory of the gate scripts) and print, per
                               harness, "expected diff N", "unexpected diff
                               M" (each case listed) and "now same K" (listed
                               cases that no longer differ: remove them);
                               exit 1 iff an unexpected difference exists
    check.py V --record        write the differing cases of V as the lists
                               (classified by classify(); a case already
                               listed keeps its class)
    check.py V --prune         drop the listed cases that no longer differ
Harnesses (the outputs of runs/17/b/gates/{testsA,testsB,rest1,rest2,rest3}.sh):
    cargo_tests      t/status, t/*.log: failing tests (TARGET::test) and
                     test binaries with a non-zero exit and no failing test
    fuzz_regressions fr20/status (count of failed runs of 20)
    integ            integ/summary.txt FAIL (simulation tools in Rust)
    integ_all        integ-kade/summary.txt FAIL (every tool in Rust)
    upstream_ref     integ-upstream-ref/summary.txt REF-OCAML-FAILS
                     (informational: OCaml against the upstream .ref files)
    kasa_cli         kasa-cli/summary.txt FAIL
    kasa_incr        kasa-incr/summary.txt FAIL (KaSaIncremental, 17e, uncommitted)
    kade_compare     kade-compare/results.jsonl verdict DIFF/ERROR
    kasa_agent       kasa-agent.log DIFF lines
    lockstep         lsc.log lines other than OK
    kamoha           kamoha/results.txt verdicts other than SAME/KNOWN
    agents_cli       agents-cli.log verdicts other than OK/KNOWN
    agent_direct     ag-rust/direct.txt lines other than OK
    agent_kappy      ag-rust/kappy.txt FAIL:/ERROR: tests and nose runs that failed
                     (python/tests with kars since Phase 18; tests/kappy before)
    agent_switchman  ag-rust/switchman.txt (count; random file names)
    agent_malformed  ag-rust/malformed.txt (count)
    agent_astfuzz    ag-rust/astfuzz.txt, astfuzz_siblings.txt (count)
    switchman        switchman/results.txt verdicts other than SAME/SAME(timeout)/KNOWN
    switchman_rec    the same for the rec-*.req sessions recorded in the run (count)
    stray            status-c*.txt against status-before.txt (never expected)
"""
import glob
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))

# class -> (step that removes it, description)
CLASSES = {
    "compiler-checks": ("17c", "new compiler checks: counter tested in the rhs, lhs/rhs site mismatch (all tools)"),
    "grammar": ("17c", "grammar / AST / lexer changes (syntax 3 working sets and guards, V4 sanity checks, AST JSON)"),
    "kasa-malformed-decl": ("17c", "KaSa stops on an uncaught Malformed_Decl raised by the new checks"),
    "kasa-output": ("17d", "KaSa output: default output (non relational properties, agent traces), debugging dumps, profiling phases, version, options"),
    "kasa-stage": ("17d", "KaSa stage oracles (dev/oracle/oracle_kasa_*): frontend, reachability and influence-map internals"),
    "data-structures": ("17c-17d", "data structures changed upstream (dataStructures/, KaSa more_datastructures: int_storage, map_wrapper, graphs)"),
    "line-shifts": ("17c-17d", "__POS__ line numbers of upstream modules that moved (error texts of the Layer-2 oracles)"),
    "new-corpus": ("17g", "the new upstream corpus reaches a known deviation of the base (e.g. an OCaml segfault the Rust port does not emulate)"),
    "kade-upstream-fix": ("17d", "KaDE: --with-symmetries with --no-views-domain fixed upstream"),
    "incremental": ("17e", "incremental KaSa (KaSaIncremental, working sets, model patches)"),
    "agents": ("17f", "agents and kappy: new requests (ProjectParse force, working sets), KaSaAgent, switchman"),
    "upstream-ref": ("info", "the new upstream .ref files against the unpatched new OCaml (both sides OCaml)"),
    "unclassified": ("?", "not attributed to a 17a class yet: investigate"),
}

COUNT_HARNESSES = ("fuzz_regressions", "agent_switchman", "agent_malformed", "agent_astfuzz", "switchman_rec")


def _read(p):
    try:
        with open(p, encoding="utf-8", errors="replace") as fh:
            return fh.read()
    except OSError:
        return None


def _lines(p):
    t = _read(p)
    return [] if t is None else t.splitlines()


def collect(V):
    """{harness: set of differing cases} for case harnesses and
    {harness: int} for count harnesses; a harness whose output is missing
    is absent."""
    cases, counts = {}, {}
    # cargo tests
    st = _lines(os.path.join(V, "t", "status")) + _lines(os.path.join(V, "t", "status-influence"))
    if st:
        s = set()
        for l in st:
            parts = l.split()
            if len(parts) < 3:
                continue
            rc, binary, target = parts[0], parts[1], parts[2]
            failed = []
            for tl in _lines(os.path.join(V, "t", binary + ".log")):
                m = re.match(r"^test (\S+) \.\.\. FAILED$", tl)
                if m:
                    failed.append(m.group(1))
            for f in failed:
                s.add("%s::%s" % (target, f))
            if rc != "0" and not failed:
                s.add("%s::<exit %s>" % (target, rc))
        cases["cargo_tests"] = s
    fr = _lines(os.path.join(V, "fr20", "status"))
    if fr:
        counts["fuzz_regressions"] = sum(1 for l in fr if not l.startswith("0 "))
    for h, d in (("integ", "integ"), ("integ_all", "integ-kade")):
        L = _lines(os.path.join(V, d, "summary.txt"))
        if L:
            cases[h] = {l.split()[1] for l in L if l.startswith("FAIL ") and len(l.split()) > 1}
    L = _lines(os.path.join(V, "integ-upstream-ref", "summary.txt"))
    if L:
        cases["upstream_ref"] = {l.split()[1] for l in L if l.startswith("REF-OCAML-FAILS ")}
    L = _lines(os.path.join(V, "kasa-cli", "summary.txt"))
    if L:
        cases["kasa_cli"] = {l.split()[1].split(":")[0] for l in L if l.startswith("FAIL ")}
    L = _lines(os.path.join(V, "kasa-incr", "summary.txt"))
    if L:
        cases["kasa_incr"] = {l.split()[1].rstrip(":") for l in L if l.startswith("FAIL ")}
    L = _lines(os.path.join(V, "kade-compare", "results.jsonl"))
    if L:
        s = set()
        for l in L:
            try:
                r = json.loads(l)
            except ValueError:
                continue
            if r.get("verdict") not in ("SAME", "SKIP") and not str(r.get("verdict", "")).startswith("KNOWN"):
                s.add(r["id"])
        cases["kade_compare"] = s
    L = _lines(os.path.join(V, "kasa-agent.log"))
    if L:
        # "DIFF src model stream k", or "DIFF cli ARGS: ocaml ... rust ..." (the case is "cli ARGS")
        cases["kasa_agent"] = {l[5:].split(": ocaml ")[0].strip() for l in L if l.startswith("DIFF ")}
    L = _lines(os.path.join(V, "lsc.log"))
    if L:
        cases["lockstep"] = {l.split()[1] for l in L if l.startswith(("DIVERGED", "MISSING", "EXTRA"))}
    L = _lines(os.path.join(V, "kamoha", "results.txt"))
    if L:
        cases["kamoha"] = {l.split()[1] for l in L if len(l.split()) > 1
                           and l.split()[0] != "SAME" and not l.startswith("KNOWN")}
    L = _lines(os.path.join(V, "agents-cli.log"))
    if L:
        cases["agents_cli"] = {l.strip() for l in L
                               if l.strip() and not l.startswith(("OK ", "KNOWN", "agents cli:", "patched_bin:"))}
    A = os.path.join(V, "ag-rust")
    L = _lines(os.path.join(A, "direct.txt"))
    if L:
        cases["agent_direct"] = {os.path.basename(l.split()[1]) + " " + l.split()[0]
                                 for l in L if len(l.split()) > 1 and l.split()[0] != "OK"}
    L = _lines(os.path.join(A, "kappy.txt"))
    if L:
        s = set()
        for l in L:
            m = re.match(r"^(FAIL|ERROR): (.*)$", l)
            # pytest's short summary (-rfE, 17f): "FAILED file::test - ..."
            mp = re.match(r"^(FAILED|ERROR) (\S+::\S+)", l)
            if m:
                s.add(m.group(2).strip())
            elif mp:
                s.add(mp.group(2))
            elif re.match(r"^FAILED \(", l):
                s.add("<nose run " + l.strip() + ">")
        cases["agent_kappy"] = s
    L = _lines(os.path.join(A, "switchman.txt"))
    if L:
        counts["agent_switchman"] = sum(1 for l in L if l.split() and l.split()[0] != "OK")
    for h, fs in (("agent_malformed", ["malformed.txt"]), ("agent_astfuzz", ["astfuzz.txt", "astfuzz_siblings.txt"])):
        n, seen = 0, False
        for f in fs:
            for l in _lines(os.path.join(A, f)):
                m = re.search(r"(\d+)/(\d+) identical", l)
                if m:
                    seen = True
                    n += int(m.group(2)) - int(m.group(1))
        if seen:
            counts[h] = n
    L = _lines(os.path.join(V, "switchman", "results.txt"))
    if L:
        # SAME(timeout): both sides gave the same answers, then neither answered
        # in time (a slow analysis on both sides): the harness's "same" (17f)
        d = {l.split()[1] for l in L if len(l.split()) > 1
             and l.split()[0] not in ("SAME", "SAME(timeout)") and not l.startswith("KNOWN")}
        # rec-<timestamp>.req: the sessions recorded by agent_compare.sh in this run (unstable names)
        cases["switchman"] = {c for c in d if not c.startswith("rec-")}
        counts["switchman_rec"] = len(d) - len(cases["switchman"])
    before = _lines(os.path.join(V, "status-before.txt"))
    s = set()
    for f in sorted(glob.glob(os.path.join(V, "status-c*.txt"))):
        for l in _lines(f):
            if l not in before and (l.startswith("??") or "output/" in l or "profiling.html" in l):
                s.add(l)
    cases["stray"] = s
    return cases, counts


def load_expected():
    exp, cnt = {}, {}
    for f in sorted(glob.glob(os.path.join(HERE, "*.tsv"))):
        h = os.path.basename(f)[:-4]
        for l in _lines(f):
            if not l.strip() or l.startswith("#"):
                continue
            p = l.split("\t")
            if h == "counts":
                cnt[p[0]] = (int(p[1]), p[2] if len(p) > 2 else "unclassified")
            else:
                exp.setdefault(h, {})[p[0]] = p[1] if len(p) > 1 else "unclassified"
    return exp, cnt


def classify(h, case, V):
    """The class of a new differing case (used by --record); a heuristic
    over the harness and the case name, refined by hand in the lists."""
    try:
        import classify as C  # dev/oracle/sync_expected/classify.py
        return C.classify(h, case, V)
    except ImportError:
        return "unclassified"


HEADER = ("# Expected differences of harness %s between the Rust port (base version)\n"
          "# and the new upstream oracle (dev/oracle/sync_expected/check.py; UPSTREAM_SYNC.md).\n"
          "# CASE<TAB>CLASS\n")


def write_lists(cases, counts, exp, cnt, V, prune_only):
    for h, s in sorted(cases.items()):
        if h == "stray":
            continue
        old = exp.get(h, {})
        if prune_only:
            new = {c: k for c, k in old.items() if c in s}
        else:
            new = {c: old.get(c) or classify(h, c, V) for c in s}
        p = os.path.join(HERE, h + ".tsv")
        if not new:
            if os.path.exists(p):
                os.remove(p)
            continue
        with open(p, "w") as fh:
            fh.write(HEADER % h)
            for c in sorted(new):
                fh.write("%s\t%s\n" % (c, new[c]))
    newc = dict(cnt)
    for h, n in counts.items():
        if prune_only:
            if h in newc:
                newc[h] = (min(n, newc[h][0]), newc[h][1])
        elif n:
            newc[h] = (n, cnt.get(h, (0, classify(h, None, V)))[1])
    newc = {h: v for h, v in newc.items() if v[0] > 0}
    p = os.path.join(HERE, "counts.tsv")
    if newc:
        with open(p, "w") as fh:
            fh.write("# Harnesses checked by count (unstable case names): HARNESS<TAB>MAX<TAB>CLASS\n")
            for h in sorted(newc):
                fh.write("%s\t%d\t%s\n" % (h, newc[h][0], newc[h][1]))
    elif os.path.exists(p):
        os.remove(p)


def main(argv):
    if not argv or argv[0].startswith("-"):
        sys.stderr.write(__doc__)
        return 2
    V = argv[0]
    cases, counts = collect(V)
    exp, cnt = load_expected()
    if "--record" in argv or "--prune" in argv:
        write_lists(cases, counts, exp, cnt, V, "--prune" in argv)
        exp, cnt = load_expected()
    tot_e = tot_u = tot_s = 0
    by_class = {}
    for h in sorted(set(cases) | set(exp)):
        if h not in cases:
            print("%-17s (no output in %s)" % (h, V))
            continue
        s, e = cases[h], exp.get(h, {})
        ex = sorted(c for c in s if c in e)
        un = sorted(c for c in s if c not in e)
        same = sorted(c for c in e if c not in s)
        for c in ex:
            by_class[e[c]] = by_class.get(e[c], 0) + 1
        tot_e += len(ex); tot_u += len(un); tot_s += len(same)
        print("%-17s expected diff %d, unexpected diff %d, now same %d" % (h, len(ex), len(un), len(same)))
        for c in un:
            print("  UNEXPECTED %s %s" % (h, c))
        for c in same[:20]:
            print("  now same   %s %s (%s)" % (h, c, e[c]))
        if len(same) > 20:
            print("  now same   ... %d more" % (len(same) - 20))
    for h in sorted(set(counts) | set(cnt)):
        if h not in counts:
            print("%-17s (no output in %s)" % (h, V))
            continue
        n, (m, k) = counts[h], cnt.get(h, (0, "unclassified"))
        ex, un = min(n, m), max(0, n - m)
        if ex:
            by_class[k] = by_class.get(k, 0) + ex
        tot_e += ex; tot_u += un; tot_s += max(0, m - n)
        print("%-17s expected diff %d (at most %d), unexpected diff %d, now same %d" % (h, ex, m, un, max(0, m - n)))
        if un:
            print("  UNEXPECTED %s %d more than expected" % (h, un))
    print("by class: " + ", ".join("%s %d (%s)" % (k, n, CLASSES.get(k, ("?",))[0]) for k, n in sorted(by_class.items())))
    print("RESULT: expected diff %d, unexpected diff %d, now same %d" % (tot_e, tot_u, tot_s))
    return 1 if tot_u else 0


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    sys.path.insert(0, HERE)
    sys.exit(main(sys.argv[1:]))
