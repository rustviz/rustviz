"""Ask rustc about the exact fields in the owner-dot controls.

Compile one insertion to metadata at a time. A rejection needs an E0382
at that operand and a second span locating its previous move.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import box_probes


def cases(src):
    source = src.read_text()
    two = ["b.0", "b.1", "b.2", "*b", "b"]
    for marker, good, bad in [
        ("two", ["b.0", "b.2"], ["b.1", "*b", "b"]),
        ("one", ["p.r#type"], ["p.name", "p"]),
        ("inside", ["rec.packet.r#type", "rec.bytes"], ["rec.packet", "rec.packet.name", "rec"]),
        ("rest", ["b.1", "b.2"], ["b.0", "*b", "b"]),
        ("empty", [], two),
        ("all", two, []),
        ("join", [], two),
    ]:
        pos = source.index(f"/* {marker} */")
        for expr in good + bad:
            statement = f"let _test = {expr};"
            amended = source[:pos] + statement + source[pos:]
            start = len(source[:pos].encode())
            yield dict(file=src.name, marker=marker, probe=expr, expected="accepted" if expr in good else "E0382",
                       span=[start, start + len(statement.encode())], text=amended)

    # The borrow checker considers all arms of an or-pattern. In
    # particular an apparently redundant alternative can still consume
    # a field on an imaginary edge before drop elaboration.
    for case, function, fields in [
        ("or_pattern_three_places", "main", ["t.0", "t.1", "t.2"]),
        ("or_pattern_join_review", "parent", ["t.1.1", "t.2.1"]),
        ("or_pattern_join_review", "temporary_parent", ["t.1.1", "t.2.1"]),
    ]:
        src = box_probes.fixtures / (case + ".rs")
        source = src.read_text()
        if function == "temporary_parent":
            # The original scrutinee is a temporary. Bind the same
            # tuple in this companion control to permit a later use.
            needle = "match (flag, a, b) {"
            offset = source.index(needle, source.index("fn temporary_parent("))
            source = source[:offset] + "let t = (flag, a, b);\n    match t {" + source[offset + len(needle):]
        pos = source.index("\n}", source.index("fn " + function + "("))
        for expr in fields:
            statement = f"\n    let _test = {expr};"
            amended = source[:pos] + statement + source[pos:]
            start = len(source[:pos].encode())
            yield dict(file=src.name, marker=function, probe=expr, expected="E0382",
                       span=[start, start + len(statement.encode())], text=amended)


if __name__ == "__main__":
    source, root = map(Path, sys.argv[1:])
    root.mkdir(exist_ok=True, parents=True)
    box_probes.root = root.resolve()
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        reports = list(pool.map(box_probes.test, enumerate(cases(source))))
    (root / "field-probes.json").write_text(json.dumps(reports, indent=1) + "\n")
    bad = [e for e in reports if not e["agreed"]]
    print(len(reports), "field probes", len(bad), "disagreements")
    for e in bad[:3]:
        print(e)
    assert not bad
