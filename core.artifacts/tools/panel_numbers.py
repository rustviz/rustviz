"""Validate every numeric mention against the actual code and the old file evidence.

The reference set is the last file-numbered run. Claim and label are
independent inputs. Preserve every difference, including removed dates.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from xml.etree import ElementTree as ET
import sys, os, json, gzip, html, re

before, root = map(Path, sys.argv[1:])
refs = re.compile(r"(?:moved on |Until |dropped on )(L\d+(?:, L\d+)*(?: or L\d+)?)")


def numbered(cs):
    for x in cs:
        claim = x["claim"]
        if not isinstance(claim, dict):
            continue
        for tag, record in claim.items():
            if tag in ("MovedOut", "ItMovedOut"):
                yield tag, record["lines"]
            if tag in ("Borrowed", "UntilDrop") and record.get("line"):
                yield tag, [record["line"]]


def check(k):
    def read(d):
        return json.load(gzip.open(d / "pages" / (k + ".json.gz")))

    p = read(root)
    q = read(before)
    counts = Counter()
    examples = []

    def note(k, v=None):
        counts[k] += 1
        if v is not None:
            examples.append([k, v])

    code = {}
    for node in ET.fromstring(p["code_panel"]).iter():
        if node.get("data-rv-kind") != "code_line":
            continue
        num = int(node.get("data-rv-line"))
        printed = int(next(a for a in node if a.get("class") == "line-number").text)
        assert printed == num and num not in code
        code[num] = "".join(node.itertext()).lstrip().removeprefix(str(printed)).strip()
    mapping = {int(a): b for a, b in (p["checks"].get("rows") or {}).items()}
    shifted = {v for n, v in mapping.items() if v != n}
    if set(code) != set(mapping.values()):
        note("code and map differ", sorted(set(code) ^ set(mapping.values()))[:6])
    if p["code_panel"] != q["code_panel"]:
        note("changed code")
    if sorted(p["claims"]) != sorted(q["claims"]):
        note("changed mark ids")
    for node in ET.fromstring(p["timeline_panel"]).iter():
        mid = node.get("data-rv-id")
        if mid is None:
            continue
        text = html.unescape(node.get("data-tooltip-text", ""))
        rows = [
            int(r)
            for group in refs.findall(text)
            for r in re.findall("L([0-9]+)", group)
        ]
        actual = list(numbered(p["claims"].get(mid, [])))
        if rows != [r for tag, s in actual for r in s]:
            note("words and claims differ", [mid, text, actual])
        for tag, s in actual:
            if not set(s) <= set(code):
                note("outside code panel", [mid, text, s])
            note("numbered " + tag)
            if shifted.intersection(s):
                note("after hidden lines " + tag)
        prior = list(numbered(q["claims"].get(mid, [])))
        expected = [(tag, [mapping.get(n) for n in s]) for tag, s in prior]
        if actual == expected:
            if expected != prior:
                note("renumbered", mid)
        elif [v for v in expected if v[0] != "Borrowed"] == [
            v for v in actual if v[0] != "Borrowed"
        ]:
            note("deadline change", [mid, prior, actual])
        else:
            note("different evidence", [mid, prior, expected, actual])
    return counts, examples


if __name__ == "__main__":
    total = Counter()
    pages = Counter()
    data = {}
    files = sorted(json.load(open(root / "sources.json")))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (counts, v) in zip(
            files, pool.map(check, files, chunksize=6), strict=True
        ):
            total.update(counts)
            pages.update(counts.keys())
            if v:
                data[k] = v
    out = {k: [n, pages[k]] for k, n in total.most_common()}
    print(root.name, "numbered claims", out)
    (root / "panel.json").write_text(json.dumps(out, indent=1) + "\n")
    (root / "panel.json.gz").write_bytes(
        gzip.compress(json.dumps(data, ensure_ascii=False).encode(), mtime=0)
    )
