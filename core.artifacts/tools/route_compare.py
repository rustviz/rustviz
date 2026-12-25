"""Require the same compiler inputs, claims, marks and displayed words
across a change in the routing of arrows. Use compressed outputs of pages.py.
"""

import collections, gzip, json, os, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as xml


def panel(svg):
    root = xml.fromstring(svg)
    # A mark can have more than one element, including a separate
    # hit target. Keep multiplicity even at coincident locations.
    labels = []
    for e in root.iter():
        properties = tuple(
            sorted((k, v) for k, v in e.attrib.items() if k.startswith("data-"))
        )
        if properties:
            labels.append(
                (
                    e.tag,
                    properties,
                    "".join(e.itertext()) if e.tag.endswith(("text", "tspan")) else "",
                )
            )
    return sorted(labels)


def compare(args):
    before, after, name = args

    def load(root):
        return json.load(gzip.open(root / "pages" / (name + ".json.gz")))

    a, b = load(before), load(after)
    errors = []
    changes = []
    if a["claims"] != b["claims"]:
        errors.append("claims")
    for key in a["checks"].keys() | b["checks"].keys():
        if a["checks"].get(key) != b["checks"].get(key):
            errors.append(key)
    for key in ("code_panel", "timeline_panel"):
        if a[key] != b[key]:
            changes.append(key)
            if panel(a[key]) != panel(b[key]):
                errors.append(key + " labels")
    if a["height"] != b["height"]:
        changes.append("taller" if b["height"] > a["height"] else "shorter")
    return dict(
        name=name,
        old=a["height"],
        new=b["height"],
        marks=len(b["checks"]["marks"]["elements"]),
        labels=len(b["claims"]),
        changes=changes,
        errors=sorted(errors),
    )


def run(before, after, dest):
    keys = lambda root: set(json.loads((root / "sources.json").read_text()))

    def ok(root):
        return {p.name[:-8] for p in (root / "pages").glob("*.json.gz")}

    a, b = ok(before), ok(after)
    assert keys(before) == keys(after)
    assert a == keys(before)
    names = sorted(a & b)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        docs = list(pool.map(compare, [(before, after, k) for k in names], chunksize=5))
    summarize(a, b, docs, dest)


def summarize(a, b, docs, dest):
    counts = collections.Counter()
    failed = {}
    for row in docs:
        counts.update(row["changes"])
        if row["errors"]:
            failed[row["name"]] = row["errors"]
    old, new = (sum(r[k] for r in docs) for k in ("old", "new"))
    data = dict(
        total=len(a),
        compared=len(docs),
        failed_to_draw=sorted(a - b),
        changes=counts,
        marks=sum(r["marks"] for r in docs),
        entries=sum(r["labels"] for r in docs),
        height_before=old,
        height_after=new,
        percent=round((new / old - 1) * 100, 5),
        errors=failed,
    )
    print({k: v for k, v in data.items() if k != "errors"})
    print(
        "errors",
        len(failed),
        collections.Counter(k for v in failed.values() for k in v),
    )
    dest.mkdir(exist_ok=True, parents=True)
    (dest / "geometry.json").write_text(
        json.dumps(data, indent=2, sort_keys=True) + "\n"
    )
    (dest / "geometry.json.gz").write_bytes(
        gzip.compress(json.dumps(docs, sort_keys=True).encode(), mtime=0)
    )
    assert docs and not failed and a == b


if __name__ == "__main__":
    run(*map(Path, sys.argv[1:]))
