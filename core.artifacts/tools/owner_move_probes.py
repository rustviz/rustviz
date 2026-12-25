"""Probe the outliving sibling and the alternatives for moving a Box."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
import box_probes


def inputs(root):
    src = box_probes.fixtures / "rare/nested_drop_choices.rs"
    source = src.read_text()
    hole = source.index("\n}", source.index("fn field(f: Bag)"))
    yield src, source, hole, "sibling", ["f.other"], ["f", "f.item"]
    src = root / "owners.rs"
    source = src.read_text()
    for name in ("empty", "maybe", "intact_or_gone", "full", "choice", "none", "new"):
        hole = source.index("/* " + name + " */")
        places = ["b", "*b"]
        if name in ("new", "full"):
            yield src, source, hole, name, places, []
        else:
            yield src, source, hole, name, [], places
    for fixture in ("1787_box_emptied_return_if", "1743_return_if_rebox"):
        src = box_probes.fixtures / ("rv3_issues/" + fixture + ".rs")
        source = src.read_text()
        yield src, source, source.index("b } else"), "refilled", ["&b", "&*b"], []
        yield src, source, source.index("q }"), "other", [], ["b", "*b"]


def cases(root):
    for file, source, pos, name, good, bad in inputs(root):
        for expr in good + bad:
            statement = " let _test = " + expr + "; "
            text = source[:pos] + statement + source[pos:]
            start = len(source[:pos].encode())
            yield dict(file=file.name, marker=name, probe=expr, expected="accepted" if expr in good else "E0382",
                       span=[start, start + len(statement.encode())], text=text)


if __name__ == "__main__":
    folder, output = map(Path, sys.argv[1:])
    output.mkdir(parents=True, exist_ok=True)
    box_probes.root = output.resolve()
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(box_probes.test, enumerate(cases(folder))))
    (output / "owner-probes.json").write_text(json.dumps(results, indent=1) + "\n")
    bad = [r for r in results if not r["agreed"]]
    print(len(results), "owner probes", len(bad), "errors", bad[:1])
    assert not bad
