"""Run the original measures unchanged, and also include the two new crates.

Usage: python3 -IB current_counts.py COUNTS EMPTY_SCRATCH OUTPUT
In the supplementary view the source directories of the page and words
crates appear under src. The words crate uses the path the text measure
reads. No file in the worktree or the supplied measures is changed.
"""

from pathlib import Path
import subprocess, sys, shutil

counts, scratch, output = map(Path, sys.argv[1:4])
home = Path("rustviz-plugin")
code = home / "src"


def tree(target):
    for source, dest in [
        (code, target),
        (home / "page/src", target / "page"),
        (home / "words/src", target / "account"),
    ]:
        for path in sorted(source.rglob("*.rs")):
            rel = path.relative_to(source)
            if "tests" in rel.parts:
                continue
            new = dest / rel
            new.parent.mkdir(parents=True, exist_ok=True)
            assert not new.exists()
            shutil.copyfile(path, new)


def run(script, root, f):
    print("== " + script.name + " ==", file=f)
    p = subprocess.run(
        [sys.executable, "-IB", str(script), str(root)], text=True, capture_output=True
    )
    for line in p.stdout.splitlines():
        print(line.rstrip(), file=f)
    if p.returncode or p.stderr:
        print("Exit", p.returncode, p.stderr, file=f)
    return p.returncode


output.mkdir(exist_ok=True, parents=True)
scratch.mkdir(parents=True)
tree(scratch / code)
bad = 0
with (output / "counts.txt").open("w") as f:
    print("Unchanged measures in the worktree", file=f)
    for script in sorted(counts.glob("*.py")):
        bad += run(script, Path.cwd(), f)
    print("\nSupplementary view of all three crates", file=f)
    print(
        "page/src appears under page and words/src under account. Standalone test directories are omitted here.",
        file=f,
    )
    for name in ("one-answer", "own-reasoning"):
        bad += run(counts / (name + ".py"), scratch, f)
assert not bad, bad
