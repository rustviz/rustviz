"""Ask if a cleanup can complete without executing this drop.

Walk the compiler's post-elaboration basic blocks, including every
ordinary successor of a flag or discriminant test. Compare the result
to the checker and to statements on the finished page. Keep gaps in
this comparison, particularly transformed locals, for review.
"""

from collections import Counter, defaultdict
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import gzip, json, os, argparse
from xml.etree.ElementTree import fromstring


def tag(place):
    return (place["local"], json.dumps(place["projection"], sort_keys=True))


def encounters(start, group, edges, act):
    """Can entry avoid all selected actions? Do not assume a cycle exits."""
    todo = list(start)
    seen = set()
    while todo:
        bb = todo.pop()
        if bb in seen or bb in act:
            continue
        if bb not in group or not edges[bb]:
            return False
        seen.add(bb)
        todo.extend(edges[bb])
    return bool(start and act)


def graph(b):
    data = {z["bb"]: z for z in b["runtime_graph"] if not z["cleanup"]}
    edges = {bb: [t for t in z["targets"] if t in data] for bb, z in data.items()}
    todo = [0] if 0 in data else []
    visit = set()
    while todo:
        u = todo.pop()
        if u not in visit:
            visit.add(u)
            todo.extend(edges[u])
    group = defaultdict(set)
    enters = defaultdict(set)
    for bb in visit:
        row = data[bb]["at"]
        if row:
            group[tuple(row)].add(bb)
            if bb == 0:
                enters[tuple(row)].add(bb)
        for v in edges[bb]:
            other = data[v]["at"]
            if other and other != row:
                enters[tuple(other)].add(v)
    drops = defaultdict(set)
    for r in b["runtime"]:
        bb = r["runtime"][0]
        if bb not in visit or not r["at"] or not r["glue"]:
            continue
        drops[tuple(r["at"]), tag(r["place"])].add(bb)
    raw = {}
    for (at, p), ids in drops.items():
        if not enters[at] or not group[at]:
            continue
        must = encounters(enters[at], group[at], edges, ids)
        if must:
            assert not encounters(enters[at], group[at], edges, set())
            assert not encounters(enters[at] | {-1}, group[at], edges, ids)
        raw[at, p] = dict(enter=sorted(enters[at]), calls=sorted(ids), must=must)
    return raw


def captions(page):
    c = page["checks"]
    uses = defaultdict(list)
    labels = None
    for mid, i in c["marks"]["elements"]:
        if c["marks"]["list"][i]["kind"] != "Dot":
            continue
        m = c["marks"]["list"][i]
        for j, q in enumerate(page["claims"].get(mid, [])):
            cl = q["claim"]
            if not isinstance(cl, dict):
                continue
            kind = next(iter(cl))
            if kind not in (
                "DroppedIfThere",
                "ItsDropped",
                "OldDropped",
                "RemainingDropped",
                "PartsDropped",
            ):
                continue
            cs = []
            for k, z in c["steps"][str(i)][j]:
                b, part = m["reason"]["parts"][k]
                f = part["causes"][z]["fact"]
                if isinstance(f, dict):
                    for fact in ("Cleanup", "Member"):
                        if fact in f and (b, f[fact]) not in cs:
                            cs.append((b, f[fact]))
            if not cs:
                continue
            if labels is None:
                labels = {
                    e.get("data-rv-id"): json.loads(e.get("data-rv-details"))["items"]
                    for e in fromstring(page["timeline_panel"]).iter()
                    if e.get("data-rv-details")
                }
            lines = [
                d["text"]
                for d, ids in zip(labels.get(mid, []), c["bullets"][str(i)])
                if j in ids
            ]
            for b, n in cs:
                uses[b, n].append(
                    dict(
                        mid=mid,
                        j=j,
                        kind=kind,
                        conditional=kind == "DroppedIfThere"
                        or bool(cl[kind].get("conditional")),
                        together=len(cs),
                        claim=q,
                        text=lines,
                    )
                )
    return uses


def inspect(path):
    page = json.load(gzip.open(path))
    c = page["checks"]
    stats = Counter()
    records = []
    bodies = {b["body"]: b for b in c["rustc"]}
    dots = None
    for w in c["witnesses"]:
        if not w["cleanup"]:
            continue
        body = w["body"]
        b = bodies[body]
        normal = graph(b)
        stats["matched graph places"] += len(normal)
        stats["compulsory graph places"] += sum(d["must"] for d in normal.values())
        extra = [
            (v["end"][0], p[0])
            for v in b["blocks"]
            if not v["cleanup"]
            for p in v["checked_targets"]
            if p not in v["targets"]
        ]
        for i, occ in enumerate(w["cleanup"]):
            at = tuple(w["locations"][occ["at"]])
            place = occ["place"]
            name = (
                "replacement"
                if occ["replaced"]
                else "part" if place["projection"] else "whole"
            )
            instruction = occ.get("instruction", place)
            seen = normal.get((at, tag(instruction)))
            if instruction != place:
                stats["field of one instruction"] += 1
            original = occ["original"]
            end = occ["frequency"]
            stats["occurrences"] += 1
            stats[original + " to " + end] += 1
            must = seen and seen["must"]
            stats[
                ("compulsory" if must else "optional" if seen else "unmatched")
                + " graph to "
                + end
            ] += 1
            if original == "Always" and end == "Sometimes":
                stats["downgraded " + name] += 1
            if not (
                must
                and end != "Always"
                or original == "Always"
                and end != "Always"
                or must
                and extra
                and any(val["absent"] or val["partial"] for _, val in occ["inputs"])
            ):
                continue
            if dots is None:
                dots = captions(page)
            marks = dots[body, i]
            data = dict(
                body=body,
                name=b["name"],
                loc=at,
                index=i,
                kind=name,
                graph=seen,
                checked_only=extra,
                occurrence=occ,
                dots=marks,
            )
            records.append(data)
            if must and end != "Always":
                stats["missed " + name + " " + end] += 1
            if not must or not extra or not marks:
                continue
            for dot in marks:
                if dot["together"] != 1:
                    continue
                stats["single " + name + " " + dot["kind"]] += 1
                if dot["conditional"]:
                    stats["conditional despite normal " + name] += 1
                    if dot["claim"]["claim"][dot["kind"]].get("noun") == "String":
                        stats["conditional despite normal " + name + " String"] += 1
    return stats, records


def run(root):
    names = json.load(open(root / "sources.json"))
    stats = Counter()
    cases = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        jobs = (root / "pages" / (k + ".json.gz") for k in names)
        for key, (count, rec) in zip(
            names, pool.map(inspect, jobs, chunksize=7), strict=True
        ):
            stats.update(count)
            if rec:
                cases[key] = rec
    (root / "necessary-drops.json").write_text(
        json.dumps(dict(stats=stats, cases=cases), indent=1) + "\n"
    )
    print(root, len(cases), dict(stats), flush=True)
    return sum(
        v
        for k, v in stats.items()
        if k.startswith("conditional despite normal") and not k.endswith(" String")
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directories", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} conditional drops to inspect")
