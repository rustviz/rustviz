"""Distinguish the allocation receiver of a lowered Box::drop from its contents.

Read only the independent compiler dump and the final SVG / claims. Use the
normal Box blocks in the reverse census as an index. Check the independent
origin, receiver and owner on each one. Never count cleanup-only blocks.
"""
import gzip
import html
import json
import sys
import os
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import actual, kind, owned, within


def scan(job):
    root, key, expected = job
    page = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
    captions = {e.get("data-rv-id"): html.unescape(e.get("data-tooltip-text", ""))
                for e in ElementTree.fromstring(page["timeline_panel"]).iter()
                if e.get("data-rv-kind") == "dot"}
    cells = page["checks"]["marks"]
    marks = {mid: cells["list"][index] for mid, index in cells["elements"] if mid in captions}
    records = []
    for t in page["checks"]["rustc"]:
        for block in t["runtime_graph"]:
            if block["cleanup"] or not block["box"]:
                continue
            owner = actual(t, block["box"])
            at = block["at"]
            assert block["op"] == "box" and block["bb"] == block["box"]["borrow"][0]
            old, = [x for x in expected if x[0] == t["body"] and x[1] == block["bb"] and x[4] == owner]
            drops = [e for e in t["events"] if e["k"] == "DropSite" and e["at"] == at]
            assert len(drops) == 1
            site = drops[0]
            payload = dict(owner, projection=owner["projection"] + ["deref"])
            children = [(e["runtime"][0], actual(t, e)) for e in t["runtime"]
                        if not e["cleanup"] and e["at"] == at and e["glue"] and owned(owner, actual(t, e))]
            init = [q for q in site["initialized"] if within(owner, q)]
            lost = [q for q in site["absent"] if within(owner, q)]
            if owner in lost:
                state = "owner may be absent"
            elif payload in lost and payload not in init:
                state = "payload absent"
            elif payload in lost and len(lost) == 1:
                state = "payload conditional"
            elif payload in lost:
                state = "whole or fields moved"
            elif lost:
                state = "field changes"
            else:
                state = "no missing path"
            moves = []
            for point, path, artificial in t["move_data"]["moves"]:
                q = t["move_data"]["paths"][path][1]
                if artificial or not within(owner, q):
                    continue
                row = t["sites"]["bb{}[{}]".format(*point)]["line"]
                moves.append((point, row, q))
            # Retain other exits from the same scope, e.g. return.
            shown = {}
            for mid, m in marks.items():
                if (m["body"] != t["body"] or
                        not any(p["local"] == owner["local"] for p in m["on"].get("Column", {}).get("places", []))):
                    continue
                claims = page["claims"].get(mid, [])
                if not any(set(c["claim"]) & {"OutOfScope", "OldDropped"} for c in claims):
                    continue
                shown[mid] = [m["falls"], captions[mid], claims]
            records.append(dict(body=t["body"], function=t["name"], origin=at, line=old[3],
                                block=block["bb"], allocation=block["box"], owner=owner, kind=kind(t, owner),
                                replacement=site["replace"], status=state, init=init, missing=lost, moves=moves,
                                payload_drops=children, marks=shown))
    assert len(records) == len(expected)
    return key, records


if __name__ == "__main__":
    root = Path(sys.argv[1])
    census = json.load(gzip.open(root / "drop-census-records.json.gz"))
    expected = {k: [x for x in v if x[2] == "Box"] for k, v in census.items()}
    with ProcessPoolExecutor(max_workers=int(os.environ["STEVEDORE_THREADS"])) as pool:
        entries = dict(pool.map(scan, ((root, k, v) for k, v in expected.items() if v)))
    cases = [x for group in entries.values() for x in group]
    types = Counter(x["kind"] for x in cases)
    counts = Counter(x["status"] for x in cases)
    details = Counter((x["status"], "payload drop" if x["payload_drops"] else "no payload drop",
                       "replacement" if x["replacement"] else "scope") for x in cases)
    data = dict(programs=len(entries), calls=len(cases), states=counts, owners=types,
                split=[[list(k), v] for k, v in sorted(details.items())])
    (root / "box-summary.json").write_text(json.dumps(data, indent=1) + "\n")
    with gzip.GzipFile(root / "box-calls.json.gz", "wb", mtime=0) as dest:
        dest.write(json.dumps(entries, ensure_ascii=False, separators=(",", ":")).encode())
    print(root.name, len(entries), len(cases), counts, types)
