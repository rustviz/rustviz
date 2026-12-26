"""Inspect result roles and static headers for every rustc body on the page."""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring
import gzip, html, json, os, re, sys


def kind(b):
    return b["kind"].split()[0]


def inspect(path):
    page = json.load(gzip.open(path))
    c = page["checks"]
    bs = {b["body"]: b for b in c["rustc"]}
    stats = Counter()
    categories = ("Static", "Const", "AssocConst", "AnonConst", "InlineConst")
    interest = {i: b for i, b in bs.items() if kind(b) in categories}
    for b in bs.values():
        stats["body " + kind(b)] += 1
        for v in b["vars"]:
            if v["static"]:
                stats["static use"] += 1
    tips = {}
    if interest or stats["static use"]:
        palette = dict(
            re.findall(
                r'\[data-hash="(\d+)"\] \{ fill: var\(--rv-c(\d+)\)',
                page["timeline_panel"],
            )
        )
        tips = {
            e.get("data-rv-id"): html.unescape(e.get("data-tooltip-text", ""))
            for e in fromstring(page["timeline_panel"]).iter()
            if e.get("data-rv-id")
        }
    items = {
        i: dict(
            item=b["name"],
            kind=b["kind"],
            copy=b["vars"][0]["copy_type"],
            sites=[
                e["at"]
                for e in b["events"]
                if e["k"] in ("Assignment", "CallResult")
                and e["place"] == dict(local=0, projection=[])
            ],
            headers=[],
            callers=[],
            marks=[],
        )
        for i, b in interest.items()
    }
    external = []
    paints = {}
    for mid, index in c["marks"]["elements"]:
        m = c["marks"]["list"][index]
        b = bs.get(m["body"])
        if not b:
            continue
        k = kind(b)
        i = b["body"]
        if m["kind"] == "Arrow":
            if m["to"] == "Caller" or "Caller" in (m["to"] or {}):
                stats["to caller " + k] += 1
        if i in items:
            entry = items[i]
            if m["kind"] in (
                "Arrow",
                "Dot",
                "Header",
                "Line",
                "BranchLine",
                "Function",
            ):
                entry["marks"].append([mid, tips.get(mid, "")])
                if "caller" in tips.get(mid, "") or (
                    m["kind"] == "Arrow"
                    and (m["to"] == "Caller" or "Caller" in (m["to"] or {}))
                ):
                    stats["mentions caller " + k + " " + m["kind"]] += 1
                    entry["callers"].append(mid)
        if m["kind"] != "Header" or type(m["on"]) != dict or "Column" not in m["on"]:
            continue
        col = m["on"]["Column"]
        if not col["places"]:
            continue
        p = col["places"][0]
        idx = p["local"]
        v = b["vars"][idx]
        item = None
        if idx == 0 and k == "Static" and not p["projection"]:
            item = i
            stats["initializer header"] += 1
        elif v["static"] and p["projection"] == ["deref"]:
            item = v.get("item_body")
            stats["static header"] += 1
        else:
            continue
        if item not in items:
            external.append([mid, v.get("item_path"), tips.get(mid)])
            stats["without local body"] += 1
            continue
        entry = items[item]
        label = col["label"]
        paint = palette[str(col["hash"])]
        if item in paints:
            stats["same static, more headers"] += 1
            if paint != paints[item]:
                stats["different paint"] += 1
        else:
            paints[item] = paint
        mutable = "mutability: Mut" in entry["kind"]
        words = (
            label
            + " is a static, so you can’t "
            + ("" if entry["copy"] else "move it, ")
            + "reassign it or borrow it mutably."
        )
        status = "mutable" if mutable else "Copy" if entry["copy"] else "nonCopy"
        actual = tips.get(mid, "")
        if not mutable:
            status += " present" if words in actual else " missing"
        elif "is a static" in actual:
            status += " incorrect"
        stats["header " + status] += 1
        entry["headers"].append([mid, status, actual, paint])
    for i, entry in items.items():
        if kind(bs[i]) == "Static" and not entry["headers"]:
            stats["static without header"] += 1
    return stats, (dict(items=items, external=external) if items or external else None)


def run(root):
    names = json.load(open(root / "sources.json"))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        paths = (root / "pages" / (k + ".json.gz") for k in names)
        for k, (s, d) in zip(names, pool.map(inspect, paths, chunksize=8)):
            stats.update(s)
            if d:
                cases[k] = d
    print(root.name, len(cases), stats, flush=True)
    (root / "static-items.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )


if __name__ == "__main__":
    for path in sys.argv[1:]:
        run(Path(path))
