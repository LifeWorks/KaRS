"""UB-157 (syntax-4 parser checks of counters): the expected Rust artifact
of a KaDE case is the one written by an OCaml KaDE with the same fix
(UB-157.patch).

Upstream 9eab3046a's kparser4.mly rejects every counter value of a %init,
an observable, a perturbation mixture or a created agent ("Counter should
not be tested in the rhs of a rule."), and the update of a counter that a
rule's lhs does not mention ("Left hand side/right hand side site
mismatch"); the fixed parser accepts them as the base version did, and KaDE
then writes ODEs. That output cannot be recomputed from the OCaml bytes, so
the gate reruns the case with the patched OCaml KaDE (ctx["rerun"]) and the
Rust artifact must equal its artifact byte for byte; the rule is in
patched_kade.py.
"""
import importlib.util
import os

_spec = importlib.util.spec_from_file_location(
    "known_diffs_patched_kade", os.path.join(os.path.dirname(os.path.abspath(__file__)), "patched_kade.py"))
_pk = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(_pk)


def expected(ocaml, ctx):
    return _pk.expected("UB-157", ocaml, ctx)
