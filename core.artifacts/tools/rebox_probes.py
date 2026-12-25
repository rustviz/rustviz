"""Typecheck one use of a place at a time just before replacing a Box."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import box_probes


def trials(folder):
    box = ["b", "*b"]
    pair = [*box, "b.0", "b.1"]
    rec = ["v", "v.inner", "*v.inner"]
    for marker, good, bad in [
        ("empty", ["previous"], box), ("now", box, []),
        ("gone", [], box), ("kept", box, []), ("join", [], box), ("again", box, []),
        ("refilled", box, []), ("in_place", [], box),
        ("twice", [], [*box, "**b"]), ("record", ["v.note"], rec), ("now_inner", rec, []),
        ("late", [], box), ("done", box, []), ("copy", box, []),
        ("outer", ["v.note"], rec), ("choice", [], box), ("sometimes", [], box),
        ("survives", ["b.bag", "b.number"], [*box, "b.tea"]),
        ("all_gone", ["b.number"], [*box, "b.tea", "b.bag"]),
        ("both", ["b.0", "b.2"], [*box, "b.1"]), ("some", [], pair),
        ("half", ["b.1"], [*box, "b.0"]),
    ]:
        token = f"/* {marker} */"
        file, = [src for src in folder.glob("*.rs") if token in src.read_text()]
        source = file.read_text()
        index = source.index(token)
        pos = len(source[:index].encode())
        for expr in good + bad:
            statement = f"let _test = {expr};"
            text = source[:index] + statement + source[index:]
            yield dict(file=file.name, marker=marker, probe=expr,
                       expected="accepted" if expr in good else "E0382",
                       span=[pos, pos + len(statement.encode())], text=text)


if __name__ == "__main__":
    folder, root = map(Path, sys.argv[1:])
    root.mkdir(exist_ok=True, parents=True)
    box_probes.root = root.resolve()
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        reports = list(pool.map(box_probes.test, enumerate(trials(folder))))
    (root / "reset-probes.json").write_text(json.dumps(reports, indent=1) + "\n")
    bad = [r for r in reports if not r["agreed"]]
    print(len(reports), "replacement probes", len(bad), "disagreements")
    for r in bad[:4]:
        print(r)
    assert not bad
