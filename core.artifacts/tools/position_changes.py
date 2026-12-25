"""Replay the arm entrances or expression ink on every changed input.

The arguments after the choice of step and base revision are those of
arm_changes.py. Use a new scratch directory. At the intermediate stage
the layout reserves one stroke for a position but cannot follow it
across a straight line of MIR instructions. Inspect the exact code
panel, layout, claims and height on both sides of every comparison.
"""

import sys
from pathlib import Path

step, base = sys.argv[1:3]
del sys.argv[1:3]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import arm_changes as replay

# Workers started by a fork server import this module again.
# They need the same arguments and the same stages as the parent.
sys.argv[1:1] = [step, base]


def edits():
    files = (
        replay.git("diff", "--name-only", base, "--", "rustviz-plugin")
        .decode()
        .splitlines()
    )
    for name in files:
        if name.endswith(".rs") and "tests" not in Path(name).parts:
            yield name


def install(files, i):
    for path in files:
        new = (replay.root / path).read_text()
        if i == 0:
            # A newly introduced module is unreferenced on the previous
            # revision. Never copy its implementation into the baseline.
            candidate = (
                replay.git("show", base + ":" + path).decode()
                if replay.git("ls-tree", "--name-only", base, "--", path)
                else ""
            )
        elif i == 1 and step == "entrance" and path.endswith("checker/source.rs"):
            # Remove only the recognition of a second edge of the
            # same run. Keep all the earlier rules and all checks.
            rule = "        if let Some(&n)=gap.points.iter().find(|&&n|on_way(n)) {return here(n,Crossing::Linear);}"
            assert new.count(rule) == 1
            candidate = new.replace(rule, "")
        else:
            candidate = new
        out = replay.workspace / path
        assert out.is_file(), out
        if out.read_text() != candidate:
            out.write_text(candidate)


replay.old = base
replay.stages = {
    "entrance": [
        "previous",
        "one stroke per position",
        "straight path through the entrance",
    ],
    "inside": ["previous", "state inside the expression"],
    "selection": ["previous", "select the arm before entering its body"],
    "receipt": ["previous", "one result per evaluation"],
    "statement": ["previous", "events in one statement"],
    "evaluated": ["previous", "visits in the selected operation"],
    "boundaries": ["previous", "one outcome per written scope"],
    "references": [
        "previous",
        "nested cleanup, written ends and the last use of each reference",
    ],
    "fields": ["previous", "write and release each field"],
    "pieces": ["previous", "source pieces, closure borders and continuous stretches"],
    "word": ["previous", "written operation"],
}[step]

if __name__ == "__main__":
    replay.main(lambda: list(edits()), install, step + "-changes")
