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

Case sources (--sources, default all four):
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

patch        (17e2, uncommitted) model patches: the syntax-4 models of the
               examples and fuzz sources, each with K (--scripts) scripts
               that interleave enable/disable/print commands with
               "update file vI.ka as BASE" (vI.ka: an edited copy of the
               model: rules, initial states and declarations removed,
               modified, duplicated or added, sites added to former agent
               types, new agent types), "update file vI.ka" (a file the
               model does not have: everything is new), malformed "update"
               commands; the extra options as above (--debugging-mode, the
               debug dumps of the patches, on small models only)

--ocaml defaults to the patched KaSaIncremental of $KNOWN_DIFFS_PATCHED_BIN
when the patched-KaSa path is active (known_diffs/patched_bin.sh --kasa),
else _build/install/default/bin/KaSaIncremental; --rust to
rust/target/release/KaSaIncremental ($CARGO_TARGET_DIR honoured).

Live only: in golden replay mode (dev/oracle/golden.py) it prints a note
and exits 0.

Writes DIR/summary.txt ("OK ID", "FAIL ID: what", "SKIP ID: why" (an OCaml
timeout, or OCaml killed by SIGKILL, the OOM killer (17e2, uncommitted)),
then a count line) and, per difference, DIR/diffs/ID/{ocaml,rust}/ with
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


RULE_RE = re.compile(r"(->|<->).*@")


def edit_model(rng, text):
    """an edited copy of a syntax-4 model: 1 to 4 random edits of whole lines"""
    lines = text.split("\n")

    def cont(i):  # a line continued by a backslash, or a continuation
        return lines[i].rstrip().endswith("\\") or (i > 0 and lines[i - 1].rstrip().endswith("\\"))

    def pick(pred):
        idx = [i for i, l in enumerate(lines) if pred(l) and not cont(i)]
        return rng.choice(idx) if idx else None

    is_rule = lambda l: RULE_RE.search(l) and not l.lstrip().startswith(("%", "//", "#"))
    is_init = lambda l: l.lstrip().startswith("%init")
    is_agent = lambda l: re.match(r"\s*%agent:\s*\w+\(.*\)\s*$", l) is not None
    is_decl = lambda l: l.lstrip().startswith(("%var", "%obs", "%plot", "%mod", "%token"))
    fresh = "zz%d" % rng.randint(0, 99)
    for _ in range(rng.randint(1, 4)):
        r = rng.random()
        if r < 0.18:
            i = pick(is_rule)
            if i is not None:
                del lines[i]
        elif r < 0.30:
            i = pick(is_init)
            if i is not None:
                del lines[i]
        elif r < 0.42:
            i = pick(is_rule)
            if i is not None:
                l = lines[i]
                k = l.rindex("@")
                lines[i] = l[:k] + "@ %s" % rng.choice(["0", "1", "0.5", "2.0", "1 {3}"])
        elif r < 0.54:
            i = pick(is_rule)
            if i is not None:
                l = re.sub(r"^\s*'[^']*'", "", lines[i])
                lab = rng.choice(["", "'%s_r%d' " % (fresh, rng.randint(0, 9))])
                lines.insert(rng.randint(0, len(lines)), lab + l.lstrip())
        elif r < 0.64:
            i = pick(is_agent)
            if i is not None:
                l = lines[i].rstrip()
                inner = l[l.index("(") + 1:-1].strip()
                site = rng.choice(["%s_s" % fresh, "%s_s{u p}" % fresh, "%s_b[.]" % fresh])
                lines[i] = l[:l.index("(") + 1] + (inner + ", " if inner else "") + site + ")"
        elif r < 0.76:
            ag = "Zz%s" % fresh
            lines.append("%%agent: %s(s{u p}, b)" % ag)
            if rng.random() < 0.7:
                lines.append("'%s_create' -> %s(s{u}, b[.]) @ 1" % (fresh, ag))
            if rng.random() < 0.5:
                lines.append("'%s_flip' %s(s{u}) -> %s(s{p}) @ 1" % (fresh, ag, ag))
            if rng.random() < 0.5:
                lines.append("%%init: 3 %s()" % ag)
        elif r < 0.86:
            i = pick(is_init)
            if i is not None:
                lines.insert(rng.randint(0, len(lines)), re.sub(r"%init:\s*\S+", "%init: 7", lines[i], count=1))
        elif r < 0.93:
            i = pick(is_decl)
            if i is not None:
                del lines[i]
        else:
            # a whole chapter of rules removed
            lines = [l for i, l in enumerate(lines) if not (is_rule(l) and not cont(i))]
    return "\n".join(lines)


def patch_script(rng, text, base, nvariants):
    cmds = []
    for v in range(nvariants):
        cmds += script(rng, text).decode().split("\n")[:-1][: rng.randint(0, 4)]
        cmds = [c for c in cmds if c not in ("quit", "q")]
        r = rng.random()
        if r < 0.75:
            cmds.append("update file v%d.ka as %s" % (v, base))
        elif r < 0.85:
            cmds.append("update file v%d.ka" % v)
        elif r < 0.92:
            cmds.append(rng.choice(["update file", "update file v%d.ka %s" % (v, base),
                                    "update file v%d.ka as" % v, "update   file v%d.ka" % v]))
        else:
            cmds.append("update file %s as %s" % (base, base))
    cmds += [c for c in script(rng, text).decode().split("\n")[:-1][: rng.randint(0, 4)] if c not in ("quit", "q")]
    return ("\n".join(cmds) + "\n").encode()


def patch_cases(models, k, seed, max_bytes, out):
    cases = []
    d = os.path.join(out, "patch-models")
    os.makedirs(d, exist_ok=True)
    for i, (syn, path, src) in enumerate(models):
        if str(syn) != "4":
            continue
        try:
            text = open(path, errors="replace").read()
        except OSError:
            continue
        if len(text) > max_bytes:
            continue
        name = (os.path.basename(path) if src == "fuzz" else os.path.relpath(path, REPO)).replace("/", "_")
        for j in range(k):
            rng = random.Random("patch %d %s %d" % (seed, name, j))
            base = os.path.basename(path)
            nv = rng.choice([1, 1, 2, 3])
            files = [path]
            for v in range(nv):
                vd = os.path.join(d, "%s-%d" % (name, j))
                os.makedirs(vd, exist_ok=True)
                vp = os.path.join(vd, "v%d.ka" % v)
                with open(vp, "w") as f:
                    f.write(edit_model(rng, text))
                files.append(vp)
            args = ["--current-chapter", base] if src == "fuzz" or j % 2 == 1 else [base]
            extra = EXTRA[(i + j) % len(EXTRA)]
            if extra == ["--debugging-mode"] and len(text) > 3000:
                extra = []
            cases.append({"id": "patch-%s-%s-%d" % (src, name, j), "args": extra + args,
                          "stdin": patch_script(rng, text, base, nv), "dir": None, "files": files})
    return cases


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
            if str(syn) == "3":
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
        if side == "ocaml" and code == -9:
            # killed from outside (the OOM killer: an analysis whose
            # mvbdus grow without bound, on both sides) (17e2, uncommitted)
            shutil.rmtree(work, ignore_errors=True)
            return case["id"], "SKIP", "OCaml killed (SIGKILL)"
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
    ap.add_argument("--sources", default="integration,examples,fuzz,patch")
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
    s0, n = (int(x) for x in a.fuzz.split(":"))
    fmodels = fuzz_models(out, s0, n) if ("fuzz" in srcs or "patch" in srcs) else []
    if "fuzz" in srcs:
        cases += model_cases("fuzz", fmodels, 1, a.seed, a.max_bytes)
    if "patch" in srcs:
        cases += patch_cases([(syn, p, "examples") for syn, p in example_models()]
                             + [(syn, p, "fuzz") for syn, p in fmodels], a.scripts, a.seed, a.max_bytes, out)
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
