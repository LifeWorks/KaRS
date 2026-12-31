"""UB-160 (the syntax-4 parser checks of %var, %obs and %init expressions
were located at the whole model): the expected Rust artifact of a KaDE case
is the one written by an OCaml KaDE with the same fix (UB-160.patch). The
gate reruns the case with the patched OCaml KaDE (ctx["rerun"]); the rule
is in patched_kade.py.
"""
import importlib.util
import os

_spec = importlib.util.spec_from_file_location(
    "known_diffs_patched_kade", os.path.join(os.path.dirname(os.path.abspath(__file__)), "patched_kade.py"))
_pk = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_pk)


def expected(ocaml, ctx):
    return _pk.expected("UB-160", ocaml, ctx)
