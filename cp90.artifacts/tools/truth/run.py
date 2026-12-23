"""run.py SET... : draws and checks c2, book, learner, q, m, n; from the worktree's root, with TMPDIR set.

Needs `cargo build -p rustviz-plugin -p rustviz-cli` first. Writes $TMPDIR/sets/SET.txt (the programs),
$TMPDIR/pages (drawn pages: move them away after a change to the product) and $TMPDIR/out/SET.tsv (verdicts)."""
import os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
T, HERE = Path(os.environ["TMPDIR"]), Path(__file__).resolve().parent
PARTS = {"c2": 1, "book": 1, "learner": 3, "q": 4, "m": 4, "n": 4}
NAME = {"learner": "lr"}
for d in ("sets", "pages", "out"): (T / d).mkdir(exist_ok=True)
jobs = []
for s in sys.argv[1:]:
    d = Path("rustviz-plugin/tests") / s if s in ("book", "learner") else HERE.parent / "programs" / s
    all_ = sorted(map(str, d.glob("*.rs")))
    for i in range(PARTS[s]):
        name = s if PARTS[s] == 1 else f"{NAME.get(s, s)}{i}"
        (T / f"sets/{name}.txt").write_text(" ".join(all_[i::PARTS[s]])); jobs.append(name)
def check(name):
    subprocess.run([sys.executable, str(HERE / "drawall.py"), f"{T}/sets/{name}.txt", f"{T}/pages"], check=True)
    programs = (T / f"sets/{name}.txt").read_text().split()
    with open(T / f"out/{name}.log", "w") as log:
        subprocess.run([sys.executable, "scripts/text_truth.py", "--jobs", "2", "--pages", f"{T}/pages", "--out", f"{T}/out/{name}.tsv", *programs], stdout=log, stderr=subprocess.STDOUT)
    print(name, [l for l in (T / f"out/{name}.log").read_text().split("\n") if "not checked" in l][-1:], flush=True)
with ThreadPoolExecutor(4) as ex: list(ex.map(check, jobs))
