"""Follow rustc's drop flags and compare collections of conditional field drops
with their shared statement and triangle. No values or examples are run."""

from collections import defaultdict, Counter
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import os, json, gzip, argparse
from xml.etree.ElementTree import fromstring


def outcomes(body, location, selected):
    """Enumerate only flag values used in this ladder. Take every other
    edge on normal paths, including the two arms of an untracked switch.
    The smallest surviving count is a lower bound. Ignore cleanup blocks.
    """
    graph = {s["bb"]: s for s in body["runtime_graph"] if not s["cleanup"]}
    group = {n for n, s in graph.items() if s["at"] == location}
    flags = {
        s["flag"]["local"] for n, s in graph.items() if n in group and s.get("flag")
    }
    flags = {k: i for i, k in enumerate(sorted(flags))}
    if not group or not selected or not selected <= group or len(flags) > 13:
        return None
    queue = [(0, (None,) * len(flags), ())]
    visited = set()
    exits = set()
    while queue:
        state = queue.pop()
        if state in visited:
            continue
        visited.add(state)
        if len(visited) > 150000:
            return None
        n, vals, done = state
        g = graph[n]
        a = list(vals)
        for k, value in g["writes"]:
            if k in flags:
                a[flags[k]] = value
        current = tuple(a)
        if n in selected:
            if n in done:
                return None
            done = done + (n,)
        through = g["targets"]
        z = g.get("flag")
        if z and z["local"] in flags:
            value = current[flags[z["local"]]]
            if value != None:
                through = [z["on" if value else "off"]]
        edges = [t for t in through if t in graph]
        if n in group and (not edges or any(t not in group for t in edges)):
            exits.add(done)
        for t in edges:
            queue.append((t, current, done if t in group else ()))
    return sorted(exits) or None


def proof(w, body, p, marks, ids):
    n = w["body"]
    cleanup = w["cleanup"]
    c = cleanup[ids[0]]
    selected = {bb for i in ids for bb in cleanup[i]["blocks"]}
    raw = {z["runtime"][0]: z for z in body["runtime"] if not z["cleanup"]}
    types = {bb: raw[bb]["type"] for bb in selected if bb in raw}
    ways = outcomes(body, w["locations"][c["at"]], selected)
    counts = sorted({len(v) for v in ways or []})
    omitted = {
        fact["Member"]
        for fact, why in w["gap_table"]["omitted"]
        if why == "ConditionalPart"
    }
    hidden = sorted(omitted.intersection(ids))
    places = [cleanup[i]["place"] for i in ids]
    dots = []
    member_types = set(types.values())
    for mid, num, q in marks:
        cs = p["checks"]
        causes = [(b, part) for b, part in q["reason"]["parts"] if b == n]
        if not causes:
            continue
        anchors = []
        for b, part in causes:
            for r in part["causes"]:
                f = r["fact"]
                if not isinstance(f, dict):
                    continue
                i = f.get("Cleanup", f.get("Member"))
                if i in ids and f not in part.get("omitted", []):
                    anchors.append([i, r["data"]])
        if not anchors:
            continue
        node = p["_nodes"][mid]
        pieces = json.loads(node.get("data-rv-details", "{}"))
        dots.append(
            dict(
                mid=mid,
                claims=p["claims"][mid],
                anchors=anchors,
                items=pieces.get("items", []),
                drop=node.get("data-rv-drop"),
                triangles=[z.get("style") for z in node if z.tag.endswith("polygon")],
            )
        )
    return dict(
        body=body["name"],
        node=c["at"],
        jump=c["jump"],
        point=w["locations"][c["at"]],
        ids=ids,
        hidden=hidden,
        blocks=sorted(selected),
        places=places,
        types=types,
        counts=counts,
        ways=ways,
        dots=dots,
        same=len(types) == len(selected) and len(member_types) == 1,
    )


def single(record):
    return record["counts"] == [1] and record["same"]


def told(d):
    return (
        d["drop"] == "true"
        and len(d["triangles"]) == 1
        and "fill: var(--rv-drop-notch)" in d["triangles"][0]
        and any(" is dropped here." in i["text"] for i in d["items"])
        and any("ItsDropped" in q.get("claim", {}) for q in d["claims"])
    )


def audit(path):
    page = json.load(gzip.open(path))
    c = page.get("checks", {})
    stats = Counter()
    rows = []
    for w in c.get("witnesses", []):
        groups = defaultdict(list)
        for i, k in enumerate(w["cleanup"]):
            if (
                k["member"]
                and k["in_parts"]
                and not k["replaced"]
                and k["frequency"] != "Never"
            ):
                groups[k["at"], k["jump"]].append(i)
        if not groups:
            continue
        if "_nodes" not in page:
            page["_nodes"] = {
                n.get("data-rv-id"): n
                for n in fromstring(page["timeline_panel"]).iter()
                if n.get("data-rv-id")
            }
            marks = [
                (mid, i, c["marks"]["list"][i])
                for mid, i in c["marks"]["elements"]
                if ":dot:" in mid
            ]
        body = next(b for b in c["rustc"] if b["body"] == w["body"])
        for ids in groups.values():
            stats["groups"] += 1
            stats["members"] += len(ids)
            stats["multiple"] += len(ids) > 1
            if not any(w["cleanup"][i]["frequency"] == "Sometimes" for i in ids):
                continue
            stats["with conditional member"] += 1
            row = proof(w, body, page, marks, ids)
            stats["hidden members"] += len(row["hidden"])
            if row["hidden"]:
                stats["affected groups"] += 1
                if len(row["hidden"]) == len(ids):
                    stats["all hidden"] += 1
                    if not row["ways"]:
                        stats["unknown"] += 1
                    elif min(row["counts"]) > 0:
                        stats["drop unavoidable and hidden"] += 1
                    else:
                        stats["empty path possible"] += 1
            if single(row) and len(ids) > 1:
                stats["one survivor of same type"] += 1
                if any(told(d) for d in row["dots"]):
                    stats["solid"] += 1
            rows.append(row)
    return stats, rows


def run(d):
    keys = json.loads((d / "sources.json").read_bytes())
    totals = Counter()
    pages = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        files = [d / "pages" / (k + ".json.gz") for k in keys]
        for k, (stats, rows) in zip(
            keys, pool.map(audit, files, chunksize=7), strict=True
        ):
            totals.update(stats)
            pages.update(label for label, count in stats.items() if count)
            if rows:
                cases[k] = rows
    (d / "joint-drops.json").write_text(
        json.dumps(
            dict(stats=totals, pages=pages, cases=cases), indent=1, ensure_ascii=False
        )
        + "\n"
    )
    print(d.name, totals, pages, flush=True)
    return totals["drop unavoidable and hidden"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", nargs="+", type=Path)
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} missing joint drops")
