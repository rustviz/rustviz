#!/usr/bin/env python3
"""probe.py PAGES_DIR PROGRAM.rs... : asks rustc about what the trial's line texts claim.

For each line text that stands alone on its variable and first row, one use is
inserted behind that row and only compiled:  `let _ = &x;` (can it be read?) and
`let _ = &mut x;` (can it be changed?). Rows where a statement can't stand, code
behind a jump, and shadowed names are skipped. Prints every contradiction."""
import os, re, subprocess, sys, tempfile, collections
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks
RUSTC = os.path.expanduser("~/.rustup/toolchains/nightly-2026-05-01-aarch64-apple-darwin/bin/rustc")
OWN = {"E0381", "E0382", "E0499", "E0502", "E0503", "E0505", "E0506", "E0594", "E0596", "E0713", "E0716", "E0597", "E0507"}
pages = Path(sys.argv[1]); work = Path(tempfile.mkdtemp(prefix="probe-"))
jobs = []; skipped = 0
def claims(t):
    """(readable, changeable) as the text says it; None: it says nothing."""
    if re.search(r"never runs|isn’t used any more", t): return None, None
    if re.search(r"[Yy]ou can’t use \S+ as a whole", t): return False, False
    if re.search(r"[Yy]ou can’t use|has no value yet", t): return False, False
    if "you can’t move" in t: return True, False      # a Cell: readable by reference
    if "you can read" in t or "isn’t mut, so" in t or "You can only read it" in t: return True, False
    if "You can read and change it" in t: return True, True
    if re.search(r" (owns|holds|is) an? ", t): return True, None
    return None, None
for f in map(Path, sys.argv[2:]):
    p = pages / (f.stem + ".txt")
    if not p.exists(): continue
    lines = f.read_text().split("\n"); group = collections.defaultdict(set)
    for i, st, a, b in marks(p):
        m = re.match(r"(.+?)@L(\d+)(?:-(\d+))?:(line|bracket|branch_line)", i)
        if not m or not b or "_gray" in st: continue
        name = re.sub(r"@b\d+_p\d+", "", m[1])
        group[name, int(m[2])].add(b)
    for (name, n), ts in group.items():
        src = lines[n - 1].split("//")[0].rstrip()
        if len(ts) != 1 or not re.fullmatch(r"[a-z_]\w*(\.\w+)*", name) or not src.endswith((";", "{", "}")) or re.search(r"\b(return|break|continue|panic!|match|struct|enum|impl|trait|loop)\b", src) or src.strip() in ("};",) \
           or re.search(r"\([^()]*$|\[[^\[\]]*$", src) or re.search(r"[({]\s*$", src) and not re.search(r"\b(fn|if|else|for|while)\b.*\{$|^\s*\{$", src):
            skipped += 1; continue
        t = next(iter(ts)); r, w = claims(t)
        if " from L" in t.split(" ", 3)[1:3].__str__(): skipped += 1; continue
        for want, use in ((r, f"let _ = &{name};"), (w, f"let _ = &mut {name};")):
            if want is not None: jobs.append((f, n, name, want, use, t))
        if r is None and w is None: skipped += 1
def ask(a):
    k, (f, n, name, want, use, t) = a
    l = f.read_text().split("\n"); l.insert(n, use)
    q = work / f"p{k}.rs"; q.write_text("\n".join(l))
    kind = [] if re.search(r"^(pub )?fn main\b", "\n".join(l), re.M) else ["--crate-type=lib"]
    r = subprocess.run([RUSTC, "--edition=2024", "--emit=metadata", "-Awarnings", "--out-dir", str(work), str(q), *kind], capture_output=True, text=True)
    codes = set(re.findall(r"error\[(E\d+)\]", r.stderr))
    if r.returncode and not codes & OWN: return "skip", a, r.stderr[:160]
    # (An error elsewhere means our insertion keeps a borrow alive: for `&x` it can't.)
    return ("ok" if (r.returncode == 0) == want else "WRONG"), a, ",".join(sorted(codes)) or "accepted"
with ThreadPoolExecutor(int(os.environ.get("JOBS", 4))) as pool: res = list(pool.map(ask, enumerate(jobs)))
c = collections.Counter(r[0] for r in res)
for s, (k, (f, n, name, want, use, t)), why in res:
    if s == "WRONG": print(f"{f.stem} L{n} {use}  text says {'yes' if want else 'no'}, rustc: {why}\n    {t}")
print(f"{len(jobs)} questions from line texts: {c['ok']} confirmed, {c['WRONG']} contradicted, {c['skip']} not decidable; {skipped} lines not asked")
