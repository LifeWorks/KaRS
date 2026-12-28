#!/usr/bin/env python3
"""Differential harness of KaSaIncremental (17e, uncommitted): the OCaml and
the Rust binaries read the same commands on stdin.

    python3 -I dev/oracle/kasa_incremental_compare.py --out DIR
        [--ocaml BIN] [--rust BIN] [--jobs N] [--timeout S]
        [--sources integration,examples,fuzz] [--fuzz SEED0:N]
        [--scripts K] [--seed S] [--max-bytes B]

Each case runs both binaries in fresh, separate working directories with
the same arguments and the same stdin, and compares the exit code, stdout,
stderr and every file left behind (masked as kasa_compare.py does: the
"Analysis launched at" line, the version of "Kappa Static Analyzer (...)",
the CPU times; profiling.html only by existence).

Case sources (--sources, default all three):
  integration  the READMEs of tests/integration/incremental/*
               (`cat command.txt | KaSaIncremental ARGS`), in a copy of the
               test directory
  examples     the models of examples/ and tests/integration/ smaller than
               --max-bytes (default 20000), read in syntax 4, each with K
               (--scripts, default 3) random command scripts: script j of a
               model reads it with its own working sets when j mod 3 = 0,
               with --current-chapter (every rule and initial state in the
               working set) when j mod 3 = 1, with --rules-in-working-set
               and 1 to 3 random indexes when j mod 3 = 2
  fuzz         the kafuzz models of --fuzz SEED0:N (default 9820000:150,
               generated into DIR/fuzz-models), syntax as kafuzz picks it,
               --current-chapter, one script each
A random script (seeded by --seed, the model and j) is 4 to 14 commands
among: enable/disable of indexes (single, comma or space separated lists,
out of range ones included), of labels of the model (quoted), of an unknown
label, malformed ones (unclosed quote, empty name, bad index list),
"print ws", "print rules", "print result", "p", "o cm", "o im", "help",
empty lines and unknown commands; it ends with "quit" or at the end of
the input. Extra options in turn: none, --verbosity-level-for-reachability-analysis
Medium, --debugging-mode (small models only), --contact-map-accuracy-level
High, --influence-map-accuracy-level High.

"update file" (model patches) is part of the integration READMEs only.

--ocaml defaults to the patched KaSaIncremental of $KNOWN_DIFFS_PATCHED_BIN
when the patched-KaSa path is active (known_diffs/patched_bin.sh --kasa),
else _build/install/default/bin/KaSaIncremental; --rust to
rust/target/release/KaSaIncremental ($CARGO_TARGET_DIR honoured).

Live only: in golden replay mode (dev/oracle/golden.py) it prints a note
and exits 0.

Writes DIR/summary.txt ("OK ID", "FAIL ID: what", "SKIP ID: why", then a
count line) and, per difference, DIR/diffs/ID/{ocaml,rust}/ with
stdout/stderr/exit and the produced files. Exit status 1 when a case
differs.
"""
import argparse
import multiprocessing
import os
import random
import re
import shlex
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
INTEG = os.path.join(REPO, "tests", "integration")

LAUNCH_RE = re.compile(rb"^.*Analysis launched at .*$\n?", re.M)
VERSION_RE = re.compile(rb"Kappa Static Analyzer \([^)\n]*\)")
CPU_RE = re.compile(rb"CPU time: [0-9.e+-]+ s\.")
TOOK_RE = re.compile(rb"execution took [0-9.e+-]+ s\.")


def mask(b):
    b = LAUNCH_RE.sub(b"", b)
    b = CPU_RE.sub(b"CPU time: T s.", b)
    b = TOOK_RE.sub(b"execution took T s.", b)
    return VERSION_RE.sub(b"Kappa Static Analyzer (VERSION)", b)


def produced(root):
    out = {}
    for d, dirs, files in os.walk(root):
        dirs[:] = [x for x in dirs if not os.path.islink(os.path.join(d, x))]
        for f in files:
            p = os.path.join(d, f)
            if os.path.islink(p):
                continue
            with open(p, "rb") as fh:
                out[os.path.relpath(p, root)] = fh.read()
    return out


# ---------------------------------------------------------------------------
# cases: {"id", "args", "stdin" (bytes), "dir": None | test dir to copy, "files": [abs paths to copy]}

def integration_cases():
    cases = []
    d = os.path.join(INTEG, "incremental")
    for test in sorted(os.listdir(d)):
        readme = os.path.join(d, test, "README")
        if not os.path.isfile(readme):
            continue
        for line in open(readme, errors="replace"):
            m = re.match(r'\s*cat\s+(\S+)\s*\|\s*"\$\{KAPPABIN\}"KaSaIncremental\b(.*)$', line)
            if not m:
                continue
            stdin = open(os.path.join(d, test, m.group(1)), "rb").read()
            cases.append({"id": "integ-" + test, "args": shlex.split(m.group(2)), "stdin": stdin,
                          "dir": os.path.join(d, test), "files": []})
    return cases


def labels_of(text):
    return sorted(set(re.findall(r"^\s*(?:\[[^\]]*\]\s*)?'([^'\n]+)'", text, re.M)))


def n_elements(text):
    return len(re.findall(r"@", text)) + len(re.findall(r"%init", text))


EXTRA = [[], ["--verbosity-level-for-reachability-analysis", "Medium"], ["--debugging-mode"],
         ["--contact-map-accuracy-level", "High"], ["--influence-map-accuracy-level", "High"]]


def script(rng, text):
    labels = labels_of(text)
    n = max(4, n_elements(text) + 2)
    cmds = []
    for _ in range(rng.randint(4, 14)):
        r = rng.random()
        verb = rng.choice(["enable", "disable"])
        if r < 0.40:
            k = rng.choice([1, 1, 1, 2, 3])
            idx = [str(rng.randint(-1, n)) for _ in range(k)]
            sep = rng.choice([",", ", ", " "])
            cmds.append("%s %s" % (verb, sep.join(idx)))
        elif r < 0.55 and labels:
            cmds.append("%s '%s'" % (verb, rng.choice(labels)))
        elif r < 0.60:
            cmds.append(rng.choice(["%s 'no_such_label'" % verb, "%s 'unclosed" % verb, verb,
                                    "%s x1" % verb, "%s 1,,2" % verb, "%s ''" % verb]))
        elif r < 0.90:
            cmds.append(rng.choice(["print ws", "print working set", "print rules", "p rules",
                                    "print result", "p", "o cm", "output contact map", "o im",
                                    "output influence map", "p ws"]))
        else:
            cmds.append(rng.choice(["", "help", "h", "bogus command", "  print ws  "]))
    if rng.random() < 0.5:
        cmds.append(rng.choice(["quit", "q"]))
    return ("\n".join(cmds) + "\n").encode()


def model_cases(src, models, k, seed, max_bytes):
    cases = []
    for i, (syn, path) in enumerate(models):
        try:
            text = open(path, errors="replace").read()
        except OSError:
            continue
        if len(text) > max_bytes:
            continue
        name = (os.path.basename(path) if src == "fuzz" else os.path.relpath(path, REPO)).replace("/", "_")
        for j in range(k):
            rng = random.Random("%d %s %d" % (seed, name, j))
            base = os.path.basename(path)
            if src == "fuzz" or j % 3 == 1:
                args = ["--current-chapter", base]
            elif j % 3 == 2:
                n = max(2, n_elements(text))
                ws = sorted(rng.sample(range(n), min(n, rng.randint(1, 3))))
                args = ["--rules-in-working-set", ",".join(str(x) for x in ws), base]
            else:
                args = [base]
            if syn == "3":
                args = ["-syntax", "3"] + args
            extra = EXTRA[(i + j) % len(EXTRA)]
            if extra == ["--debugging-mode"] and len(text) > 3000:
                extra = []
            cases.append({"id": "%s-%s-%d" % (src, name, j), "args": extra + args,
                          "stdin": script(rng, text), "dir": None, "files": [path]})
    return cases


def example_models():
    out = []
    for root in ("examples", os.path.join("tests", "integration")):
        for d, _, files in os.walk(os.path.join(REPO, root)):
            if "/output" in d:
                continue
            for f in sorted(files):
                if f.endswith(".ka"):
                    out.append(("4", os.path.join(d, f)))
    return sorted(out)


def fuzz_models(out, seed0, n):
    sys.path.insert(0, os.path.join(REPO, "dev", "fuzz"))
    import kafuzz  # noqa: E402
    d = os.path.join(out, "fuzz-models")
    os.makedirs(d, exist_ok=True)
    models = []
    for s in range(seed0, seed0 + n):
        text, syn, _ = kafuzz.generate(s, None)
        p = os.path.join(d, "case%d.ka" % s)
        with open(p, "w") as f:
            f.write(text)
        models.append((syn, p))
    return models


# ---------------------------------------------------------------------------

def setup(root, case):
    os.makedirs(root)
    if case["dir"] is not None:
        for f in os.listdir(case["dir"]):
            if f in ("output", "error.log", "LOG", "README"):
                continue
            shutil.copy(os.path.join(case["dir"], f), os.path.join(root, f))
    for f in case["files"]:
        shutil.copy(f, os.path.join(root, os.path.basename(f)))
    return root


def run(binary, cwd, args, stdin, timeout):
    try:
        p = subprocess.run([binary] + args, cwd=cwd, input=stdin, stdout=subprocess.PIPE,
                           stderr=subprocess.PIPE, timeout=timeout, preexec_fn=os.setpgrp)
        return p.returncode, p.stdout, p.stderr, False
    except subprocess.TimeoutExpired as e:
        return None, e.stdout or b"", e.stderr or b"", True


def compare(job):
    cfg, case = job
    work = os.path.join(cfg["out"], "work", case["id"])
    shutil.rmtree(work, ignore_errors=True)
    res = {}
    for side in ("ocaml", "rust"):
        root = setup(os.path.join(work, side), case)
        before = set(produced(root))
        code, out, err, to = run(cfg[side], root, case["args"], case["stdin"], cfg["timeout"])
        files = {k: v for k, v in produced(root).items() if k not in before}
        res[side] = (code, mask(out), err, to, files)
        if side == "ocaml" and to:
            shutil.rmtree(work, ignore_errors=True)
            return case["id"], "SKIP", "OCaml timeout"
    o, r = res["ocaml"], res["rust"]
    what = []
    if r[3]:
        what.append("rust timeout")
    if o[0] != r[0]:
        what.append("exit %s/%s" % (o[0], r[0]))
    if o[1] != r[1]:
        what.append("stdout")
    if o[2] != r[2]:
        what.append("stderr")
    for f in sorted(set(o[4]) | set(r[4])):
        a, b = o[4].get(f), r[4].get(f)
        if a is None or b is None:
            what.append("file %s %s" % (f, "missing in rust" if b is None else "only in rust"))
        elif os.path.basename(f) != "profiling.html" and mask(a) != mask(b):
            what.append("file " + f)
    if not what:
        shutil.rmtree(work, ignore_errors=True)
        # how much the case exercised: the OCaml exit code, the results
        # printed, the toggles that changed the working set
        return case["id"], "OK", "(exit %s, results %d, toggles %d)" % (
            o[0], o[1].count(b"* Non relational properties"),
            len(re.findall(rb"^> (?:En|Dis)abling", o[1], re.M)))
    d = os.path.join(cfg["out"], "diffs", case["id"])
    shutil.rmtree(d, ignore_errors=True)
    for side in ("ocaml", "rust"):
        s = os.path.join(d, side)
        os.makedirs(s)
        code, out, err, to, _ = res[side]
        open(os.path.join(s, "stdout"), "wb").write(out)
        open(os.path.join(s, "stderr"), "wb").write(err)
        open(os.path.join(s, "exit"), "w").write("%s%s\n" % (code, " timeout" if to else ""))
        shutil.copytree(os.path.join(work, side), os.path.join(s, "cwd"), symlinks=True)
    open(os.path.join(d, "stdin"), "wb").write(case["stdin"])
    open(os.path.join(d, "args"), "w").write(" ".join(shlex.quote(a) for a in case["args"]) + "\n")
    shutil.rmtree(work, ignore_errors=True)
    if b"is not ported yet" in res["rust"][2]:
        what.append("UNPORTED")
    return case["id"], "FAIL", ", ".join(what)


def default_ocaml():
    d = os.path.join(REPO, "_build", "install", "default", "bin", "KaSaIncremental")
    try:
        return subprocess.run([os.path.join(HERE, "known_diffs", "patched_bin.sh"), "--kasa", "KaSaIncremental", d],
                              stdout=subprocess.PIPE, check=True).stdout.decode().strip()
    except (OSError, subprocess.CalledProcessError):
        return d


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--ocaml")
    ap.add_argument("--rust")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--timeout", type=int, default=120)
    ap.add_argument("--sources", default="integration,examples,fuzz")
    ap.add_argument("--fuzz", default="9820000:150")
    ap.add_argument("--scripts", type=int, default=3)
    ap.add_argument("--seed", type=int, default=17)
    ap.add_argument("--max-bytes", type=int, default=20000)
    a = ap.parse_args()
    import golden
    if golden.mode() == "replay":
        # no golden files for this harness yet: it needs the OCaml binary
        print("kasa incremental: skipped (golden replay mode, live harness only)")
        return 0
    out = os.path.abspath(a.out)
    os.makedirs(out, exist_ok=True)
    tgt = os.environ.get("CARGO_TARGET_DIR") or os.path.join(REPO, "rust", "target")
    cfg = {"out": out, "timeout": a.timeout,
           "ocaml": os.path.abspath(a.ocaml or default_ocaml()),
           "rust": os.path.abspath(a.rust or os.path.join(tgt, "release", "KaSaIncremental"))}
    print("ocaml: %s\nrust: %s" % (cfg["ocaml"], cfg["rust"]), flush=True)
    srcs = a.sources.split(",")
    cases = []
    if "integration" in srcs:
        cases += integration_cases()
    if "examples" in srcs:
        cases += model_cases("examples", example_models(), a.scripts, a.seed, a.max_bytes)
    if "fuzz" in srcs:
        s0, n = (int(x) for x in a.fuzz.split(":"))
        cases += model_cases("fuzz", fuzz_models(out, s0, n), 1, a.seed, a.max_bytes)
    with multiprocessing.Pool(a.jobs) as pool:
        results = pool.map(compare, [(cfg, c) for c in cases], chunksize=1)
    n = {"OK": 0, "FAIL": 0, "SKIP": 0}
    with open(os.path.join(out, "summary.txt"), "w") as f:
        for cid, v, what in sorted(results):
            n[v] += 1
            f.write("%s %s%s\n" % (v, cid, (" " + what if v == "OK" else ": " + what) if what else ""))
        line = "kasa incremental: %d cases, %d OK, %d FAIL, %d SKIP" % (len(results), n["OK"], n["FAIL"], n["SKIP"])
        f.write(line + "\n")
    print(line)
    return 1 if n["FAIL"] else 0


if __name__ == "__main__":
    sys.exit(main())
