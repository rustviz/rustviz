"""Ask the same checks about pages with one omission or underline changed."""

from pathlib import Path
import json, gzip, sys, re
from collections import Counter
from xml.etree import ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parent))
from skip_bindings import page
from hover_links import audit


def check(now, out):
    out.mkdir(exist_ok=True)
    caught = Counter()
    sources = json.loads((now / "sources.json").read_text())
    for k, changes in map(json.loads, gzip.open(now / "mark-pairs.jsonl.gz")):
        p = json.load(gzip.open(now / "pages" / (k + ".json.gz")))
        assert not page(p)[1]
        marks = p["checks"]["marks"]["list"]
        for l, x, r, y in changes:
            if x and not y:
                marks.append(x[0])
                errors = page(p)[1]
                kind = x[0]["kind"]
                typ = kind if isinstance(kind, str) else next(iter(kind))
                assert errors[typ] == 1, (l, typ, errors)
                caught["restored " + typ] += 1
                marks.pop()

        src = Path(sources[k])
        raw = src.read_text().splitlines()
        xml = ET.fromstring(p["timeline_panel"])
        for n in xml.iter():
            data = n.get("data-rv-details")
            if not data:
                continue
            details = json.loads(data)
            for group in details["pieces"]:
                for seg in group:
                    row, a, b = seg
                    if row > len(raw):
                        continue
                    line = raw[row - 1]
                    m = re.search(r"//\s*rustviz\s*:\s*skip\s*$", line)
                    if not m or b != len(line[: m.start()].rstrip()):
                        continue
                    seg[2] = len(line)
                    n.set("data-rv-details", json.dumps(details))
                    p["timeline_panel"] = ET.tostring(xml, encoding="unicode")
                    path = out / (k + ".json.gz")
                    path.write_bytes(gzip.compress(json.dumps(p).encode(), mtime=0))
                    _, errors = audit((path, src))
                    assert any(
                        mid == n.get("data-rv-id") and why == "pieces"
                        for _, mid, why, _ in errors
                    ), errors
                    caught["extended over removed directive"] += 1
                    n.set("data-rv-details", data)
                    seg[2] = b
    summary = json.loads((now / "mark-pairs.json").read_text())
    assert (
        sum(v for k, v in caught.items() if k.startswith("restored "))
        == summary["removed"][0]
    )
    (out / "mutations.json").write_text(
        json.dumps(caught, indent=1, sort_keys=True) + "\n"
    )
    print(now.name, caught)


if __name__ == "__main__":
    check(*map(Path, sys.argv[1:]))
