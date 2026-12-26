"""Which part of a qualified assignment is an alternative?

Locate every receiving statement called unnecessary by M1c. Seek a
compiler path to that source and one to a different source on the same
mark. Test each pair against real, non-cleanup successors in the body.
"""

from pathlib import Path
import argparse, json, gzip, os
from concurrent.futures import ProcessPoolExecutor
from collections import Counter, defaultdict
from xml.etree.ElementTree import fromstring


def verify(b):
    # Remove back edges with an explicit DFS of the compiler's blocks.
    edges = {
        n: [k for k, _ in bb["targets"] if not b["blocks"][k]["cleanup"]]
        for n, bb in enumerate(b["blocks"])
    }
    seen, done, cuts = {0}, set(), set()
    stack = [(0, iter(edges[0]))]
    while stack:
        u, rest = stack[-1]
        v = next(rest, None)
        if v is None:
            done.add(u)
            stack.pop()
        elif v in seen:
            if v not in done:
                cuts.add((u, v))
        else:
            seen.add(v)
            stack.append((v, iter(edges[v])))

    def path(start, end):
        todo = [(start, [start])]
        visited = {start}
        while todo:
            u, p = todo.pop()
            if u == end:
                return p
            for v in edges[u]:
                if v not in visited and (u, v) not in cuts:
                    visited.add(v)
                    todo.append((v, p + [v]))
        return []

    def split(f, a, b):
        i = f["at"]
        l, r = f["along"]
        if path(a, b) or path(b, a):
            return None
        if i in seen and not {l, r} - set(edges[i]) and l != r:
            p = path(l, a)
            q = path(r, b)
            if p and q:
                return dict(
                    fork=i,
                    first=p,
                    second=q,
                    direct=True,
                    cross=bool(path(l, b) or path(r, a)),
                )
        # Independently find the actual branch. Its successor through
        # the false-edge terminator still reaches only one operand.
        p = path(0, a)
        q = path(0, b)
        if not p or not q:
            return None
        index = next((j for j, (m, n) in enumerate(zip(p, q)) if m != n), None)
        if index:
            return dict(
                fork=p[index - 1],
                first=p[index:],
                second=q[index:],
                direct=False,
                recorded=i,
                along=[l, r],
            )

    return split


def inspect(job):
    fp, questions = job
    page = json.load(gzip.open(fp))
    count = Counter()
    result = []
    cases = []
    c = page["checks"]
    ws = {b["body"]: b for b in c["witnesses"]}
    raw = {b["body"]: b for b in c["rustc"]}
    items = {
        e.get("data-rv-id"): json.loads(e.get("data-rv-details"))["items"]
        for e in fromstring(page["timeline_panel"]).iter()
        if e.get("data-rv-kind") == "dot" and e.get("data-rv-details")
    }
    paths = {}
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] != "Dot":
            continue
        claims = page["claims"].get(mid, [])
        group = []
        for n in range(len(claims)):
            for a, j in c["steps"][str(i)][n]:
                body, part = m["reason"]["parts"][a]
                z = part["causes"][j]
                data = z["data"].get("Event", {}).get("what", {})
                store = data.get("Store") or data.get("Transfer", {}).get(
                    "Result", {}
                ).get("to", {}).get("value")
                if not store:
                    continue
                kind = next(iter(store))
                if kind == "Into":
                    v = store["Into"]["supply"]
                    kind = v if isinstance(v, str) else next(iter(v))
                loc = ws[body]["locations"][z.get("supplier", z["at"])]
                own = next(
                    item["text"]
                    for item, ns in zip(items[mid], c["bullets"][str(i)])
                    if n in ns
                )
                group.append((n, body, loc, z, kind, own))
        if not group:
            continue
        for n in set(g[0] for g in group):
            claim = claims[n]
            tag = next(iter(claim["claim"]))
            cond = bool(claim.get("may"))
            how = "possible" if cond else "certain"
            these = [x for x in group if x[0] == n]
            _, body, loc, z, kind, own = these[0]
            count[" ".join((how, kind))] += 1
            marked = [
                k
                for k in questions
                if k["mark"] == mid and k["tag"] == tag and k["sentence"] == own
            ]
            assert len(marked) < 2, (fp, mid, n)
            if not marked and not (cond and kind == "Value"):
                continue
            if body not in paths:
                paths[body] = verify(raw[body])
            alternatives = []
            for _, _, pos, source, _, _ in these:
                for f in source.get("forks", []):
                    for other, b, q, r, k, words in group:
                        if other == n or b != body or words == own:
                            continue
                        proof = paths[b](f, pos[0], q[0])
                        if proof:
                            alternatives.append(
                                dict(
                                    step=pos,
                                    piece=source.get("piece"),
                                    other=q,
                                    other_piece=r.get("piece"),
                                    words=words,
                                    **proof,
                                )
                            )
            events = [
                (e["k"], e.get("op"), e.get("place"))
                for e in raw[body]["events"]
                if e["at"] == loc
            ]
            row = dict(
                mark=mid,
                tag=tag,
                kind=kind,
                own=own,
                step=loc,
                events=events,
                others=[o[-1] for o in group if o[0] != n],
                proof=alternatives,
            )
            if marked:
                count["M1c " + kind] += 1
                count["M1c proved" if alternatives else "M1c review"] += 1
                if any(a["direct"] for a in alternatives):
                    count["direct"] += 1
                if any(a["direct"] and not a["cross"] for a in alternatives):
                    count["separate"] += 1
                result.append(row)
            if cond and kind == "Value":
                count["possible Value with alternatives"] += bool(alternatives)
                cases.append(row)
    return count, result, cases


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pages", type=Path)
    cli.add_argument("out", type=Path)
    cli.add_argument(
        "--findings", type=Path, help="M1 output, defaults to OUT/before.jsonl"
    )
    cli.add_argument("--focus", action="store_true", help="reported programs only")
    cli.add_argument(
        "--baseline", action="store_true", help="record earlier results for comparison"
    )
    args = cli.parse_args()
    p, out = args.pages, args.out
    out.mkdir(exist_ok=True, parents=True)
    q = defaultdict(list)
    for z in map(json.loads, open(args.findings or out / "before.jsonl")):
        if z["property"].startswith("M1c"):
            q[z["program"]].append(z)
    keys = json.load(open(p / "sources.json"))
    if args.focus:
        keys = q
    stats = Counter()
    evidence = {}
    weak = {}
    jobs = [(p / "pages" / (k + ".json.gz"), q.get(k, [])) for k in keys]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (sub, result, cases) in zip(
            keys, pool.map(inspect, jobs, chunksize=12), strict=True
        ):
            stats.update(sub)
            if result:
                evidence[k] = result
            if cases:
                weak[k] = cases
    print(stats)
    (out / "evidence.json").write_text(
        json.dumps(dict(stats=stats, reported=evidence, values=weak), indent=1) + "\n"
    )

    expected = sum(map(len, q.values()))
    matched = sum(map(len, evidence.values()))
    if not expected or matched != expected:
        raise SystemExit(f"M1c matched {matched} of {expected}")
    if stats["separate"] != expected and not args.baseline:
        raise SystemExit(
            f"M1c directly explained by separate arms at recorded fork {stats['separate']} of {expected}"
        )
