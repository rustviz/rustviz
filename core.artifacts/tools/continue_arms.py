"""Hold the statements fixed in both directions of the narrow/wide guard pair.

Pass a reader directory containing invariance.py, a scratch directory
and an output directory. Use the normal --checks driver (pages.py).
The original mismatch remains in format-pairs.json.
"""

from pathlib import Path
import gzip, json, os, re, subprocess, sys


def source(inputs):
    stem = "p3_5_multiline_spurious_temp_"

    def read(which):
        return (inputs / (stem + which + ".rs")).read_text()

    wide, narrow = read("wide"), read("narrow")
    flat = re.sub(r"\{\s*continue;\s*\}", "continue,", narrow)
    tall = wide.replace(
        "=> continue,", "=> {\n                continue;\n            }"
    )
    assert flat.count("continue,") == tall.count("continue;") == 2
    return {
        "wide": wide,
        "narrow": narrow,
        "wide_blocks": tall,
        "narrow_expressions": flat,
    }


def run(oracle, work, out):
    sys.path.insert(0, str(oracle.resolve()))
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import invariance as inv
    from operand_probes import check

    src = source(oracle / "generated/pairs")
    inputs = work / "programs"
    inputs.mkdir(exist_ok=True, parents=True)
    for k, s in src.items():
        (inputs / (k + ".rs")).write_text(s)
    subprocess.run(
        [
            sys.executable,
            "-IB",
            str(Path(__file__).with_name("pages.py")),
            str(work / "render"),
            "--checks",
            "--suite",
            str(inputs),
        ],
        check=True,
    )
    out.mkdir(exist_ok=True, parents=True)
    docs = {
        k: json.load(gzip.open(work / "render" / "pages" / (k + ".json.gz")))
        for k in src
    }
    bodies = {}
    sizes = {}
    for k, d in docs.items():
        c = d["checks"]
        (b,) = [r["body"] for r in c["rustc"] if r["name"] == "long"]
        (w,) = [r for r in c["witnesses"] if r["body"] == b]
        bodies[k] = w
        sizes[k] = dict(
            nodes=len(w["locations"]),
            edges=len(w["edges"]),
            statements=len(w["operations"]),
            gaps=[[a, b] for a, b, *_ in w["cuts"]],
        )
    errors = []
    expected = bodies["wide"]
    for name, w in bodies.items():
        for field in ["locations", "edges", "active"]:
            if w[field] != expected[field]:
                errors.append([name, field])
    pairs = {}
    for first, second in [
        ("narrow", "wide"),
        ("narrow_expressions", "wide"),
        ("narrow", "wide_blocks"),
    ]:
        key = first + " and " + second
        a, b = (docs[n]["timeline_panel"] for n in (first, second))
        diff = inv.compare_prop3_up_to_lines(a, b, key)
        pairs[key] = diff
        print(key, list(diff) if diff else "pass")
        if first == "narrow" and second == "wide":
            if not diff or set(diff) != {
                "cause",
                "states_only_narrow",
                "states_only_wide",
            }:
                errors.append(key)
        elif diff:
            errors.append(key)
    answers = []
    # Identify both new insertion points without relying on line numbers.
    for key in ("narrow", "wide_blocks"):
        text = src[key]
        first, last = (m.start() for m in re.finditer("continue;", text))
        answers.append(check((key, False, "base", text, "", None)))
        for point, where, test, code in [
            ("guarded holder", first, "let _: &String = &s;", None),
            ("payload has moved", first, "let _ = &item;", "E0382"),
            ("still empty", last, "let _ = &item;", None),
            ("after guard", first, "let _ = &out;", None),
            ("after empty case", last, "let _ = &out;", None),
            ("iterator input", first, "let _ = &items;", "E0382"),
        ]:
            op = "/* probe */ " + test
            answers.append(
                check((key, False, point, text[:where] + op + text[where:], op, code))
            )
    bad = [(v["case"], v["point"]) for v in answers if not v["ok"]]
    print(len(answers), "rustc inputs", bad, "graph or page", errors)
    result = dict(source=src, shape=sizes, pairs=pairs, answers=answers, errors=errors)
    (out / "continue-arms.json").write_text(
        json.dumps(result, indent=2, ensure_ascii=False) + "\n"
    )
    assert not errors and not bad


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
