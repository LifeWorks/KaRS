"""UB-159 (syntax 3 printed `adding init` on stdout for each `%init` of a
`%working_set` block): the expected Rust artifact of a KaDE case is the one
written by an OCaml KaDE with the same fix (UB-159.patch, the print
removed). The gate reruns the case with the patched OCaml KaDE
(ctx["rerun"]); the rule is in patched_kade.py.
"""
import importlib.util
import os

_spec = importlib.util.spec_from_file_location(
    "known_diffs_patched_kade", os.path.join(os.path.dirname(os.path.abspath(__file__)), "patched_kade.py"))
_pk = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_pk)


def expected(ocaml, ctx):
    return _pk.expected("UB-159", ocaml, ctx)
