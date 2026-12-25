"""Ask rustc whether the owner, payload and siblings can still be used.

Insert one move or read at a time. Require E0382 at the new use and an
earlier move span on every rejected probe. Metadata only.
"""
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

here = Path(__file__).resolve().parent
controls = here.parent / "round4/box-payload/controls"
fixtures = here.parents[1] / "rustviz-plugin/tests"


def cases():
    # (test file, body, insertion before, accepted, rejected)
    definitions = [
        (fixtures / "box_contents_move_string.rs", "main", None, ["s"], ["b", "*b"]),
        (fixtures / "box_contents_move_pattern.rs", "main", None, ["n"], ["b", "*b"]),
        (fixtures / "box_deref_assign.rs", "main", None, ["b", "*b"], []),
        (fixtures / "book/c15_10_box_string_move.rs", "main", None, ["c", "*c"], ["b", "*b"]),
    ]
    for body, before, accepted in [
        ("intact", None, True), ("moved", "let s =", True), ("moved", None, False),
        ("by_match", None, False), ("selected", None, False), ("both", None, False),
        ("early", "return;", False), ("early", None, True),
        ("refilled", "*b =", False), ("refilled", None, True),
        ("reset", "b = Box::new", False), ("reset", None, True),
        ("conditional_fill", None, False),
    ]:
        values = ["b", "*b"]
        if before == "let s =":
            values = ["&b", "&*b"]
        if before == "*b =":
            values += ["&b", "&*b"]
        definitions.append((controls / "whole.rs", body, before, values if accepted else [], [] if accepted else values))
    for body, accepted, rejected in [
        ("sibling", ["b.tag"], ["b", "*b", "b.name"]),
        ("all_fields", [], ["b", "*b", "b.name", "b.tag"]),
        ("conditional_member", ["b.tag"], ["b", "*b", "b.name"]),
        ("sole_field", ["b.n"], ["b", "*b", "b.name"]),
        ("through_member", ["w.other"], ["w", "w.inner", "*w.inner"]),
        ("through_one_way", ["w.other"], ["w", "w.inner", "*w.inner"]),
        ("twice", [], ["b", "*b", "**b"]),
    ]:
        definitions.append((controls / "fields.rs", body, None, accepted, rejected))
    for file, name, before, accepted, moved in definitions:
        source = file.read_text()
        start = source.index("fn " + name + "(")
        end = source.index("\n}", start)
        pos = source.rindex("\n", start, source.rindex(before, start, end)) + 1 if before else end + 1
        for expression in accepted + moved:
            insert = f"    let _test = {expression};\n"
            text = source[:pos] + insert + source[pos:]
            lo = len(source[:pos].encode())
            yield dict(file=file.name, function=name, before=before, probe=expression,
                       expected="E0382" if expression in moved else "accepted",
                       span=[lo, lo + len(insert.encode())], text=text)


def test(job):
    index, trial = job
    tc = Path(os.environ["TC"])
    dest = root / "box-probes" / str(index)
    dest.mkdir(parents=True, exist_ok=True)
    path = dest / "input.rs"
    path.write_text(trial.pop("text"))
    cmd = [str(tc / "bin/rustc"), "--sysroot", str(tc), "--edition=2024", "--crate-name=user_code",
           "--crate-type=lib", "--emit=metadata", "--error-format=json", "--out-dir", str(dest), str(path)]
    result = subprocess.run(cmd, cwd=dest, capture_output=True, timeout=60)
    (dest / "diag.jsonl").write_bytes(result.stderr)
    lo, hi = trial["span"]
    errors = []
    for note in map(json.loads, result.stderr.splitlines()):
        if note["level"] != "error" or not note.get("code"):
            continue
        spans = [[v["is_primary"], v["byte_start"], v["byte_end"], v["label"]]
                 for v in note["spans"] if Path(v["file_name"]) == path]
        errors.append([note["code"]["code"], note["message"], spans])
    if trial["expected"] == "accepted":
        agreed = result.returncode == 0 and not errors
    else:
        # Moving the allocation can also prevent the next line from
        # refilling it. Require a separate diagnostic explicitly pointing
        # to the inserted move as the cause of that later error.
        direct = [d for d in errors if any(p and lo <= a < b <= hi for p, a, b, _ in d[2])]
        agreed = (result.returncode != 0 and len(direct) == 1 and
                  all(e[0] == trial["expected"] for e in errors)
                  and any(not p and a < b < lo and "moved" in (s or "")
                          for p, a, b, s in direct[0][2])
                  and all(any(p and a >= hi for p, a, _, _ in spans)
                          and any(not p and lo <= a < b <= hi and "moved" in (s or "")
                                  for p, a, b, s in spans)
                          for _, _, spans in errors if spans != direct[0][2]))
    return dict(trial, errors=errors, agreed=agreed)


if __name__ == "__main__":
    root = Path(sys.argv[1]).resolve()
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results = list(pool.map(test, enumerate(cases())))
    (root / "box-probes.json").write_text(json.dumps(results, indent=1) + "\n")
    errors = [x for x in results if not x["agreed"]]
    print(len(results), "insertions", len(errors), "disagreements")
    for x in errors[:6]:
        print(x)
    assert not errors
