"""Heuristic classes of the differences between the Rust port (base
version) and a new upstream oracle, used by check.py --record (17b). The
recorded lists are what counts: a case can be reclassified by hand there.
The classes are check.CLASSES; the patterns come from the 17a survey
(UPSTREAM_SYNC.md, "Phase 17a survey")."""
import glob
import json
import os
import re

KASA_KINDS = {"kasa_preprocessing", "kasa_filenames", "influence_map", "reachability_analysis",
              "scc", "cycle_detection", "CMSB_paper", "symmetries"}
CHECKS = re.compile(rb"Counter should not be tested|site mismatch|agent mismatch|mod component is not consistent")
MALFORMED = re.compile(rb"Malformed_Decl")
V4_SANITY = re.compile(rb"only one occurrence of the binding label|is not declared in the signature|link state")
WORKING_SET = re.compile(rb"#\[|%guard_param|%conflict|%sequential_bond|working.set|adding init")


def _grep(paths, rx):
    for p in paths:
        if os.path.isdir(p):
            for root, _, files in os.walk(p):
                for f in files:
                    if _grep([os.path.join(root, f)], rx):
                        return True
        elif os.path.isfile(p):
            try:
                with open(p, "rb") as fh:
                    if rx.search(fh.read()):
                        return True
            except OSError:
                pass
    return False


def _integ(case, d):
    kind = case.split("/")[0]
    o = os.path.join(d, "ocaml", case)
    if kind == "incremental":
        return "incremental"
    if _grep([o], MALFORMED):
        return "kasa-malformed-decl"
    if _grep([o], CHECKS):
        return "compiler-checks"
    if kind in KASA_KINDS:
        return "kasa-output"
    if _grep([o], WORKING_SET):
        return "grammar"
    return "unclassified"


def classify(h, case, V):
    if case is None:  # a count harness
        return {"agent_switchman": "agents", "agent_malformed": "agents",
                "agent_astfuzz": "grammar", "fuzz_regressions": "compiler-checks",
                "switchman_rec": "agents"}.get(h, "unclassified")
    if h == "integ":
        return _integ(case, os.path.join(V, "integ"))
    if h == "integ_all":
        return _integ(case, os.path.join(V, "integ-kade"))
    if h == "upstream_ref":
        return "upstream-ref"
    if h == "kasa_cli":
        o = os.path.join(V, "kasa-cli", "ocaml", case)
        if _grep([o + ".err", o + ".out"], MALFORMED):
            return "kasa-malformed-decl"
        return "kasa-output"
    if h == "kade_compare":
        return _kade(case, V)
    if h in ("kasa_agent", "agent_direct"):
        return "grammar"  # the Rust agents cannot read the new AST JSON (INIT / project AST)
    if h in ("kamoha", "agents_cli", "agent_kappy", "switchman"):
        return "agents"
    if h == "lockstep":
        return "compiler-checks"
    if h == "cargo_tests":
        return _cargo(case, V)
    return "unclassified"


_KADE = {}


def _kade(case, V):
    if not _KADE:
        for l in open(os.path.join(V, "kade-compare", "results.jsonl")):
            try:
                r = json.loads(l)
            except ValueError:
                continue
            _KADE[r["id"]] = r
    r = _KADE.get(case, {})
    d = os.path.join(V, "kade-compare")
    files = [os.path.join(d, "diffs", case, "ocaml.STDERR"), os.path.join(d, "diffs", case, "ocaml.STDOUT")]
    if _grep(files, CHECKS):
        return "compiler-checks"
    args = r.get("args", [])
    if "--with-symmetries" in args and "--no-views-domain" in args:
        return "kade-upstream-fix"
    if _grep(files, MALFORMED):
        return "kasa-malformed-decl"
    if _grep(files, V4_SANITY):
        return "grammar"
    return "unclassified"


# cargo test targets -> class (17b run on the merged tree; see UPSTREAM_SYNC.md)
CARGO = {
    "lockstep_tier_a": "compiler-checks", "integration_tier_a": "compiler-checks",
    "fuzz_regressions": "compiler-checks", "messages_fuzz": "compiler-checks",
    "non_utf8": "grammar", "oracle_printers": "grammar", "oracle_matching": "grammar",
    "oracle_engine": "grammar", "oracle_parse": "grammar", "oracle_compile": "grammar",
    "oracle_ast_json": "grammar", "oracle_lexer": "grammar", "oracle_lkappa_compiler": "grammar",
    "oracle_storage": "data-structures", "oracle_misc": "data-structures",
    "oracle_setmap": "line-shifts", "oracle_params": "line-shifts", "oracle_mvbdu": "line-shifts",
    "sanity_test": "kasa-stage", "oracle_reachability": "kasa-stage", "oracle_frontend": "kasa-stage",
    "oracle_influence": "kasa-stage", "oracle_numerical": "kasa-stage", "oracle_symmetries": "kasa-stage",
    "compare_ocaml": "new-corpus",
}


def _cargo(case, V):
    target = case.split("::")[0]
    test = case.split("::", 1)[1] if "::" in case else ""
    if target == "oracle_misc" and test.startswith(("hash_", "union_find_")):
        return "line-shifts"
    return CARGO.get(target, "unclassified")
