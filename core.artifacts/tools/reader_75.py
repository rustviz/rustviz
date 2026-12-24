"""Re-run the two SVG-only checks with a corrected subject and place parser.

Keep both runs. Fail if the comparison changes any unrelated finding. This
does not participate in strict truth checking or the raw reader counts.
Usage: python3 -IB reader_75.py WRITTEN_DIR DEST [v2]
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import gzip
import json
import os
from pathlib import Path
import sys
import types

sys.path.insert(0, str(Path(__file__).resolve().parent))
import reader_current

ROOT = Path(__file__).resolve().parents[1] / "reader-check"


def fixed(script):
    old = """            elif s.wid in ("1.3", "16.3", "16.4"):
                subj = s.fields.get("r")"""
    new = (
        """            elif s.wid == "16.4" and s.fields.get("r") in ("the closure", "the async block"):
                subj = s.fields["place"]
"""
        + old
    )
    assert script.count(old) == 1
    script = script.replace(old, new)
    # A capture may denote a referent. The column is named for an
    # expression, while the check indexes source variables by their roots.
    marker = "def strip_sub(name: str) -> str:"
    replace = r"""def place_root(label: str) -> str:
    pointed = re.fullmatch(r"what (.+?)(?: transitively)? points to(\..*)?", label)
    if pointed:
        label=pointed[1]
    else:
        label=label.removeprefix("the value inside ")
    return strip_sub(label.split(".")[0])


"""
    assert script.count(marker) == 1
    script = script.replace(marker, replace + marker)
    for name in ("lbl", "m.label", "m.to_label"):
        old = f'strip_sub({name}.split(".")[0])'
        assert script.count(old) == dict(lbl=1, **{"m.label": 2, "m.to_label": 1})[name]
        script = script.replace(old, f"place_root({name})")
    return script


def module(name, script):
    mod = types.ModuleType(name)
    sys.modules[name] = mod
    exec(compile(script, name, "exec"), mod.__dict__)
    return mod


def controls(r):
    assert r.place_root("what x₂ transitively points to") == "x"
    assert r.place_root("what missing points to") == "missing"
    assert r.place_root("the value inside y.z") == "y"
    assert r.place_root("whatever") == "whatever"

    def check(col, who):
        text = f"{who} can't be moved out through the closure."
        sentences, left = r.parse_tooltip(text, "header")
        assert not left and len(sentences) == 1
        props = dict.fromkeys(r.Mark.__annotations__)
        props.update(
            kind="header",
            label=col,
            var=col,
            tooltip=text,
            sentences=sentences,
            rv_id="hdr",
            body="f",
            ref_class="",
            state="",
            event="",
            header_text=col,
        )
        p = r.Page(
            "control", 1, 1, [r.Mark(**props)], source_lines=["fn f(x: &String) {}"]
        )
        return {f["rule"] for f in r.check_agreement(p) + r.check_source(p)}

    assert not (
        {"source_phantom_column", "agree_column_subject"}
        & check("what x points to", "what x points to")
    )
    assert "source_phantom_column" in check("what xyz points to", "what xyz points to")
    assert "agree_column_subject" in check("x", "y")


def findings(reader, pg):
    return reader.check_agreement(pg) + reader.check_source(pg)


def read(pair):
    f, rs = pair
    label = f.name[:-8]
    with gzip.open(f) as stream:
        pg = original.parse_page(label, json.load(stream)["timeline_panel"])
    if rs:
        pg.source_lines = Path(rs).read_text().splitlines()
    encode = lambda v: Counter(json.dumps(x, sort_keys=True) for x in v)
    raw = encode(findings(original, pg))
    adjusted = encode(findings(corrected, pg))
    differences = [
        (side, json.loads(x))
        for side, d in [("earlier", raw - adjusted), ("now", adjusted - raw)]
        for x in d.elements()
    ]
    return (
        Counter(json.loads(x)["rule"] for x in raw.elements()),
        Counter(json.loads(x)["rule"] for x in adjusted.elements()),
        differences,
    )


if __name__ == "__main__":
    root, dest = map(Path, sys.argv[1:3])
    second = "v2" in sys.argv
    os.environ["RV_READER_73"] = "1"
    detector = reader_current.current(
        (ROOT / ("v2" if second else "") / "reader_check.py").read_bytes()
    ).decode()
    original = module("raw_reader", detector)
    corrected = module("corrected_reader", fixed(detector))
    controls(corrected)
    sources = json.loads((root / "sources.json").read_text())
    work = [
        (f, sources.get(f.name[:-8]))
        for f in sorted((root / "translated").glob("*.json.gz"))
    ]
    assert work
    before, after, diffs = Counter(), Counter(), []
    import multiprocessing

    with ProcessPoolExecutor(
        max_workers=int(os.environ["STEVEDORE_THREADS"]),
        mp_context=multiprocessing.get_context("fork"),
    ) as pool:
        for a, b, d in pool.map(read, work, chunksize=10):
            before += a
            after += b
            diffs += d
    prefix = "reader2" if second else "reader"
    orig = json.loads((root / (prefix + ".json")).read_text())["counts"]
    assert all(orig[k][0] == n for k, n in before.items())
    kinds = sorted(set(before) | set(after))
    counts = {k: [before[k], after[k]] for k in kinds}
    print(root.name, prefix, len(work), counts)
    (dest / (prefix + "-places.json")).write_text(
        json.dumps(dict(pages=len(work), counts=counts), indent=1) + "\n"
    )
    (dest / (prefix + "-places.json.gz")).write_bytes(
        gzip.compress(json.dumps(diffs, ensure_ascii=False).encode(), mtime=0)
    )
    assert all(
        f["rule"]
        in {
            "agree_column_subject",
            "source_phantom_column",
            "source_missing_method_call",
        }
        for _, f in diffs
    )
