"""Challenge the audit of a captured enum and of a field replacement."""

import copy, gzip, json, sys, tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import drop_paths


def page(directory, name):
    return json.loads(
        gzip.decompress((directory / "pages" / (name + ".json.gz")).read_bytes())
    )


def parts(p):
    for w in p["checks"]["witnesses"]:
        raw = next(b for b in p["checks"]["rustc"] if b["body"] == w["body"])
        for c in w["cleanup"]:
            yield w, raw, c


def claim(p):
    for m in p["checks"]["marks"]["list"]:
        for body, part in m["reason"]["parts"]:
            for cause in part["causes"]:
                key = cause["fact"]
                if not isinstance(key, dict) or "Member" not in key:
                    continue
                t = next(w for w in p["checks"]["witnesses"] if w["body"] == body)
                c = t["cleanup"][key["Member"]]
                if "intact" in c:
                    return cause["data"]["Event"]["what"]["Destruction"]["Part"], c
    raise AssertionError("missing field event")


def challenge(key, p, expected):
    path = drop_paths.root / "pages" / (key + ".json.gz")
    path.write_bytes(gzip.compress(json.dumps(p).encode(), compresslevel=1, mtime=0))
    _, _, errors = drop_paths.audit(key)
    errors = sorted(set(k for k, *_ in errors))
    assert errors == expected, (key, errors, expected)
    return errors


def cases(src, wide):
    original = page(src, "p_003589")
    yield "whole", original, []
    for mode in [
        "sibling",
        "missing entry",
        "partial",
        "unsupported block",
        "wrong field",
        "payload frequency",
    ]:
        p = copy.deepcopy(original)
        w, raw, c = next((w, raw, c) for w, raw, c in parts(p) if "intact" in c)
        fact, _ = claim(p)
        field = c["intact"]
        err = "error incomplete field"
        if mode == "sibling":
            field["place"]["projection"][0]["field"] = 0
            yield mode, p, [err, "error wrong member"]
            continue
        if mode == "missing entry":
            field["inputs"] = []
        if mode == "partial":
            field["inputs"][0][1]["partial"] = True
        if mode == "unsupported block":
            c["blocks"] = [999999]
            err = "error block remapping"
        if mode == "wrong field":
            fact["of"]["place"] = c["place"]
            err = "error wrong member"
        if mode == "payload frequency":
            fact["frequency"] = "Conditional"
            err = "error member certainty"
        yield mode, p, [err]
    old = page(wide, "closure_0_6")
    yield "old", old, []
    for mode in ["partial owner", "different assignment", "raw absent"]:
        p = copy.deepcopy(old)
        w, raw, c = next(
            (w, raw, c) for w, raw, c in parts(p) if c["replaced"] and c["owner"]
        )
        if mode == "partial owner":
            c["owner_inputs"][0]["partial"] = True
        e = next(
            e
            for e in raw["events"]
            if e["k"] == "DropSite" and e["at"] == w["locations"][c["at"]]
        )
        if mode == "different assignment":
            e["place"]["projection"][0]["field"] = 0
        if mode == "raw absent":
            e["absent"].append(c["place"])
        yield mode, p, ["error replaced owner"]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        drop_paths.root = Path(tmp)
        (drop_paths.root / "pages").mkdir()
        results = {
            name: challenge(name, doc, expected)
            for name, doc, expected in cases(*map(Path, sys.argv[1:3]))
        }
    Path(sys.argv[3]).write_text(json.dumps(results, indent=2) + "\n")
    print(
        "untouched",
        sum(not x for x in results.values()),
        "damaged",
        sum(bool(x) for x in results.values()),
    )
