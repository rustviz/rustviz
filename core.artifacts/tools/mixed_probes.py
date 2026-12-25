"""Ask rustc about the whole and each field after combinations of moves.

Generate a program with a choice, then each way alone by retaining just
that arm. A probe takes a single additional shared reference. Compile
metadata only. Compare the cause attached to the parent on the joined
page with the fields rustc rejects on every individual way.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from itertools import product
from pathlib import Path
import os
import re
import sys
import gzip
import json

sys.path.insert(0, str(Path(__file__).parent))
from holder_gaps import compile_copy


MEMBERS = ["t", "t.0", "t.1", "t.1.0", "t.1.1", "t.2"]
LEAVES = ["t.0", "t.1.0", "t.1.1", "t.2"]
NO = ""
A = "drop(t.0);"
B = "drop(t.1.0);"
C = "drop(t.1.1);"
D = "drop(t.1);"
TAKE = "let x = t.0; drop(x);"
CAPTURE = "drop(move || drop(t.0));"
RESTORE = "t.0 = String::new();"


def choices():
    # A fixed move before, in or after the choice. A move of an owner
    # includes the component also taken directly on the other way.
    for pre, first, second, post in [
        (A, B, NO, NO), (NO, B, NO, A), (A, B, C, NO),
        (NO, A + B, TAKE, NO), (NO, TAKE, A + C, NO),
        (NO, A, CAPTURE + B, NO), (CAPTURE, C, B, NO),
        (NO, D, B, NO), (NO, C, D, NO),
        (NO, D + A, B, NO), (A, D, C, NO),
        (A, B, C, RESTORE), (A, C, NO, RESTORE + B),
        (NO, B, C, NO), (NO, NO, A, NO), (A, NO, NO, RESTORE),
        (NO, B, A + B, C), (A, B, NO, C),
        (NO, D, D, NO), (NO, A, TAKE, NO),
    ]:
        for x, y in [(first, second), (second, first)]:
            for style in ("if", "match", "compact"):
                yield pre, x, y, post, style


def source(case, which):
    before, left, right, after, style = case
    if which == 0:
        block = left
    elif which == 1:
        block = right
    elif style == "if":
        block = f"if flag {{\n        {left}\n    }} else {{\n        {right}\n    }}"
    elif style == "match":
        block = f"match flag {{\n        true => {{ {left} }}\n        false => {{ {right} }}\n    }}"
    else:
        block = f"if flag {{ {left} }} else {{ {right} }}"
    lines = [
        "fn examine(flag: bool) {",
        "    let mut t = (String::new(), (String::new(), String::new()), String::new());",
        "    " + before,
        "    " + block,
        "    " + after,
        "    let tag = ();",
        "    drop(t.2);",
        "}",
    ]
    return "\n".join(line for line in lines if line.strip()) + "\n"


def variants():
    # It is impossible for an Err payload to have existed in the Ok arm
    # (or vice versa). The whole enum in that arm includes all the flags.
    for direct, reverse, sibling, style in product(
        ("Ok", "Err"), (False, True), (False, True), ("plain", "block", "compact")
    ):
        other = "Ok" if direct == "Err" else "Err"
        arms = [f"{direct}(x) => drop(x),", f"{other}(_) => drop(t.0),"]
        if style == "block":
            arms[1] = f"{other}(_) => {{ let v = t.0; drop(v); }}"
        if reverse:
            arms.reverse()
        sep = " " if style == "compact" else "\n        "
        body = "match t.0 {" + sep + sep.join(arms) + " }"
        code = [
            "fn examine(t: (Result<String, String>, String, String)) {",
            "    drop(t.1);" if sibling else "",
            "    " + body,
            "    let tag = ();",
            "    drop(t.2);",
            "}",
        ]
        yield "\n".join(filter(bool, code)) + "\n", sibling, direct


def generate(dest):
    dest.mkdir(parents=True, exist_ok=True)
    for i, case in enumerate(choices()):
        (dest / f"mixed_{i:03}.rs").write_text(source(case, None))
    for i, (text, _, _) in enumerate(variants()):
        (dest / f"variant_{i:03}.rs").write_text(text)


def probe(job):
    dest, i, part, text, expected = job
    d = dest / str(os.getpid())
    d.mkdir(exist_ok=True, parents=True)
    line = next(j for j, s in enumerate(text.splitlines(), start=1) if "let tag" in s)
    code = text if part is None else text.replace("let tag = ();", f"let _check = &{part};")
    diags = compile_copy(d / "probe.rs", code)
    assert not any(e["code"] != "E0382" or not any(
        primary and l == line for l, primary, _ in e["labels"]
    ) for e in diags), (i, part, line, diags, code)
    return i, expected, part, diags


def groups(m):
    return [m, *m.get("also", [])]


def sites(text, field):
    rows = set()
    for i, line in enumerate(text.splitlines(), 1):
        if "let tag" in line:
            return rows
        for use in re.finditer(r"\bt(?:\.\d+)+", line):
            p = use[0]
            if field != p and not field.startswith(p + "."):
                continue
            if line[use.end():].lstrip().startswith("="):
                rows.clear()
            else:
                rows.add(i)
    raise AssertionError(text)


def read(path, original):
    with gzip.open(path) as f:
        data = json.load(f)
    row = next(i for i, s in enumerate(original.splitlines(), 1) if "let tag" in s)
    marks = data["checks"]["marks"]
    found = []
    for id, n in marks["elements"]:
        m = marks["list"][n]
        if not m.get("state") or m["on"]["Column"]["label"] != "t":
            continue
        for _, part in m["reason"]["parts"]:
            for c in part["causes"]:
                a, b = c["interval"]
                if not (a < row <= b):
                    continue
                state = c["data"]["State"]
                if isinstance(state, dict) and "Here" in state:
                    here = state["Here"]
                    if "Moved" in here:
                        m = here["Moved"]
                        reported = [dict(what=g["what"], lines=g["lines"], may=m["may"],
                                         whole=m["whole"], until_new=m["until_new"]) for g in groups(m)]
                        assert [e["claim"]["MovedOut"] for e in data["claims"][id]] == reported, (path, id)
                    found.append((id, here))
    return found


def run(dest, root):
    jobs = []
    cases = list(choices())
    for i, case in enumerate(cases):
        for arm in (None, 0, 1):
            text = source(case, arm)
            for part in [None] + MEMBERS:
                jobs.append((dest, i, part, text, arm))
    controls = list(variants())
    for i, (text, _, _) in enumerate(controls, len(cases)):
        for part in (None, "t", "t.0", "t.1", "t.2"):
            jobs.append((dest, i, part, text, None))
    answers = [dict() for _ in cases + controls]
    counts = Counter()
    errors = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for i, arm, part, diags in pool.map(probe, jobs, chunksize=5):
            assert part is not None or not diags
            counts["compilations"] += 1
            counts["E0382" if diags else "accepted"] += 1
            answers[i].setdefault(str(arm), {})[part or "unchanged"] = diags
    pages = []
    for i, case in enumerate(cases):
        name = f"mixed_{i:03}"
        d = answers[i]
        missing = lambda a: {p for p in MEMBERS if d[a][p]}
        left, right, joined = map(missing, ("0", "1", "None"))
        if joined != left | right:
            errors.append((name, "rustc join", sorted(joined), sorted(left | right)))
        always = set(LEAVES) & left & right
        current = read(root / "pages" / (name + ".json.gz"), source(case, None))
        pages.append(dict(name=name, always=sorted(always), state=current))
        if not current:
            errors.append((name, "missing parent"))
            continue
        for mark, state in current:
            counts["states"] += 1
            if not joined:
                counts["restored"] += 1
                if "Held" not in state:
                    errors.append((name, mark, state, "restored"))
                continue
            if "Moved" not in state:
                errors.append((name, mark, state, "expected move"))
                continue
            m = state["Moved"]
            fields = {v["text"] for g in groups(m) for v in g["what"]}
            if m["may"] != (not always):
                errors.append((name, mark, state, "certainty", sorted(always)))
            if not fields <= joined or m["whole"]["text"] != "t":
                errors.append((name, mark, state, "wrong member"))
            if always:
                counts["certain"] += 1
                counts["sets of rows"] += len(groups(m))
                if len({tuple(g["lines"]) for g in groups(m)}) != len(groups(m)):
                    errors.append((name, mark, state, "repeated group"))
                for g in groups(m):
                    for v in g["what"]:
                        expected = sorted(sites(source(case, None), v["text"]))
                        if g["lines"] != expected:
                            errors.append((name, mark, v, g["lines"], expected, "wrong rows"))
                if not fields <= left & right or not all(
                    any(p == f or p.startswith(f + ".") for f in fields) for p in always
                ):
                    errors.append((name, mark, state, "unconfirmed", sorted(always)))
            else:
                counts["possible"] += 1
    for i, (text, sibling, direct) in enumerate(controls):
        name = f"variant_{i:03}"
        current = read(root / "pages" / (name + ".json.gz"), text)
        pages.append(dict(name=name, sibling=sibling, direct=direct, state=current))
        rejected = {k for k, e in answers[len(cases) + i]["None"].items() if e}
        if rejected != {"t", "t.0"} | ({"t.1"} if sibling else set()):
            errors.append((name, "different unavailable members", sorted(rejected)))
        if not current:
            errors.append((name, "missing parent"))
        for mark, state in current:
            counts["variant states"] += 1
            m = state.get("Moved")
            if not m or m["may"] == sibling:
                errors.append((name, mark, state, "variant certainty"))
            elif sibling:
                if [v["text"] for v in m["what"]] != ["t.1"] or m["lines"] != [2]:
                    errors.append((name, mark, state, "sibling"))
            elif {v["text"] for v in m["what"]} != {"t.0", "the value inside " + direct}:
                errors.append((name, mark, state, "variant names"))
    print(counts, "errors", len(errors))
    z = dict(counts=counts, cases=pages, errors=errors, diagnostics=answers)
    (dest / "results.json.gz").write_bytes(gzip.compress(json.dumps(z).encode(), mtime=0))
    assert not errors


if __name__ == "__main__":
    if len(sys.argv) == 2:
        generate(Path(sys.argv[1]))
    else:
        run(*map(Path, sys.argv[1:]))
