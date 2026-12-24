"""Recheck the independent reader's header disputes against the compiler.

A header for a captured reference and one for the referent have different
MIR places. Likewise, in 'x cannot be moved out through the closure', the
closure supplies the receiver and the subject is x. Preserve every flag.
"""

import gzip, json, re, sys
from pathlib import Path
from collections import Counter

sys.path.insert(0, str(Path(__file__).resolve().parent))
from written_names import capture_heading, positions


def check(root, dest, r):
    page = root / "pages" / (r["program"] + ".json.gz")
    data = json.load(gzip.open(page))
    marks = data["checks"]["marks"]
    m = marks["list"][dict(marks["elements"])[r["mark"]]]
    b = next(b for b in data["checks"]["rustc"] if b["body"] == m["body"])
    col = m["on"]["Column"]
    [target] = col["places"]
    assert target["local"] == 1 and b["kind"] == "Closure"
    arg = b["vars"][1]
    [binding] = [x for x in arg["names"] if x["place"] == target]
    [field] = [
        s["field"] for s in target["projection"] if isinstance(s, dict) and "field" in s
    ]
    captured = arg["captures"][field]
    written = captured["place"].lstrip("*")
    assert positions(b, Path(sources[r["program"]]).read_bytes(), written, target)
    projected = capture_heading(arg, target)
    expected = projected[1] if projected else written
    label = col["label"]
    assert re.sub("[₀-₉]+", "", label) == expected
    if r["rule"] == "source_phantom_column":
        assert projected and label != written
        why = "projected place"
    else:
        cs = [s["claim"] for s in data["claims"][r["mark"]]]
        [actual] = [
            c["Declared"]["rule"]["BehindReference"]["target"]
            for c in cs
            if c.get("Declared", {}).get("what") == {"text": "the closure"}
        ]
        assert actual["text"] == label and actual["place"] == target
        assert not any(c.get("Assigning", {}).get("copies") for c in cs)
        assert "deref" in target["projection"]
        if captured["mode"] in ("Shared", "Mutable", "Unique"):
            assert target["projection"][-1] == "deref"
            why = "capture by reference"
        else:
            assert arg["ref"] and target["projection"][0] == "deref"
            why = "borrowed receiver"
    return dict(
        program=r["program"],
        body=b["name"],
        mark=r["mark"],
        reason=why,
        place=target,
        label=label,
        written=captured["place"],
        definition=binding["source"]["span"],
        receiver=(
            "&mut" if arg["ty"].startswith("&mut ") else "&" if arg["ref"] else "owned"
        ),
        capture=captured["mode"],
    )


if __name__ == "__main__":
    root, dest = map(Path, sys.argv[1:3])
    sources = json.load(open(root / "sources.json"))
    verified = []
    need = []
    for r in map(json.loads, open(root / "reader-findings.jsonl")):
        if r["rule"] not in ("agree_column_subject", "source_phantom_column") or not r[
            "mark"
        ].startswith("hdr:"):
            continue
        try:
            verified.append(check(root, dest, r))
        except (KeyError, AssertionError, ValueError, StopIteration) as err:
            need.append([r, repr(err)])
    count = Counter(x["reason"] for x in verified)
    print(root.name, "flagged headers checked", dict(count), "unresolved", len(need))
    (dest / "capture-headers.json.gz").write_bytes(
        gzip.compress(
            json.dumps(dict(verified=verified, unresolved=need)).encode(), mtime=0
        )
    )
