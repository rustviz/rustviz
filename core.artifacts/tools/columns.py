"""Every written MIR binding and column, before and after a change.

Find user locals by identity. Require the debug name at its byte span in
the source. Separate definitions reachable on a normal compiler edge from
those in code after a diverging operation or behind an impossible test.
Record the rest too, including source spans under macro expansion.
"""

from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, sys

before, after = map(Path, sys.argv[1:3])
paths = json.load(open(after / "sources.json"))
assert paths == json.load(open(before / "sources.json"))


def page(root, k):
    return json.load(gzip.open(root / "pages" / (k + ".json.gz")))["checks"]


def headers(d):
    return {
        (c["body"], p["local"])
        for m in d["marks"]["list"]
        if m["kind"] == "Header"
        for c in [m["on"]["Column"]]
        for p in c["places"]
        if not p["projection"]
    }


def one(k):
    old = headers(page(before, k))
    d = page(after, k)
    new = headers(d)
    views = defaultdict(list)
    for m in d["marks"]["list"]:
        if m["kind"] == "Header":
            c = m["on"]["Column"]
            for p in c["places"]:
                views[c["body"], p["local"]].append((c["label"], p["projection"]))
    counts = Counter()
    report = []
    src = Path(paths[k]).read_bytes()
    for v in d["rustc"]:
        b = v["body"]
        blocks = {q["end"][0]: q for q in v["blocks"]}
        if not blocks:
            continue
        valid = set()
        todo = [0]
        while todo:
            z = todo.pop()
            if z in valid or blocks[z]["cleanup"]:
                continue
            valid.add(z)
            todo.extend(
                q for q, _ in blocks[z]["targets"] if q not in blocks[z].get("invalid", ())
            )
        defs = defaultdict(set)
        for e in v["events"]:
            if e["k"] not in (
                "CallResult",
                "Assignment",
                "Parameter",
                "YieldResult",
            ) or not e.get("place"):
                continue
            if e["place"]["projection"]:
                continue
            at = tuple(e["at"])
            available = at[0] in valid and (
                e["k"] != "CallResult" or any(q in valid for q, _ in blocks[at[0]]["targets"])
            )
            defs[e["place"]["local"]].add((available, e["k"], at))
        for i, z in enumerate(v["vars"]):
            if not z["user"]:
                continue
            names = [n for n in z.get("names", []) if n["place"] == dict(local=i, projection=[])]
            spelled = []
            for a in names:
                lo, hi = a["source"]["span"]
                if src[lo:hi].decode(errors="replace").removeprefix("r#") == a["name"]:
                    spelled.append(a)
            origin = "written" if spelled else "expansion" if names else "unnamed"
            definitions = defs[i]
            arrival = (
                "argument"
                if z["arg"]
                else (
                    "received"
                    if any(x[0] for x in definitions)
                    else "off-path only" if definitions else "no store"
                )
            )
            pair = b, i
            was = pair in old
            now = pair in new
            what = "unchanged" if was == now else "gained" if now else "lost"
            for g in (
                origin,
                origin + " " + arrival,
                origin + " " + arrival + (" column" if now else " no column"),
                origin + " " + what,
            ):
                counts[g] += 1
            if was != now or not now or arrival in ("off-path only", "no store"):
                row = (spelled or names or [z])[0]["source"]["line"]
                report.append(
                    dict(
                        file=k,
                        body=b,
                        slot=i,
                        fn=v["name"],
                        origin=origin,
                        row=row,
                        name=[x["name"] for x in names],
                        arrival=arrival,
                        changes=what,
                        column=now,
                        guard=z["guard_ref"],
                        source=(spelled or names or [z])[0]["source"],
                        views=views[pair],
                        other_views=(
                            [
                                [z["name"], slot]
                                for z in d["rustc"]
                                for (body, slot), hs in views.items()
                                if z["body"] == body
                                and body != b
                                and any(t["name"] == label for t in names for label, _ in hs)
                            ]
                            if origin == "written" and not now
                            else []
                        ),
                        defs=sorted(definitions),
                        line=(
                            src.splitlines()[row - 1].decode(errors="replace").strip()
                            if 0 < row <= len(src.splitlines())
                            else ""
                        ),
                    )
                )
    return counts, report


if __name__ == "__main__":
    t = Counter()
    programs = Counter()
    details = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for c, r in pool.map(one, sorted(paths), chunksize=20):
            t.update(c)
            programs.update(c.keys())
            details.extend(r)
    counts = {k: [t[k], programs[k]] for k in sorted(t)}
    print(
        after.name,
        "bindings on",
        len(paths),
        "inputs (locals/programs)",
        {k: v for k, v in counts.items() if k.startswith("written")},
    )
    (after / "columns.json.gz").write_bytes(
        gzip.compress(
            json.dumps(
                dict(counts=counts, details=details), ensure_ascii=False, separators=(",", ":")
            ).encode(),
            mtime=0,
        )
    )
