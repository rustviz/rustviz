"""Compare named copy deliveries with the compiler read and the receiving dot."""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, sys, os, argparse
from xml.etree.ElementTree import fromstring

sys.path.insert(0, str(Path(__file__).resolve().parent))
from prior_values import one_pass


def named(store, claims, labels, sources, possible):
    value = store.get("Copied", {})
    x = value.get("from")
    y = value.get("what")
    if x not in sources or not y:
        return False
    if not any(
        cl.get("may", False) == possible
        and cl["claim"].get("CopiedTo", {}).get("what") == x
        and cl["claim"]["CopiedTo"]["to"] == y
        for cl in claims
    ):
        return False
    sentence = (
        x["text"]
        + (" may be" if possible else " is")
        + " copied into "
        + y["text"]
        + "."
    )
    return any(sentence.casefold() in label.casefold() for label in labels)


def inspect(path):
    page = json.load(gzip.open(path))
    c = page["checks"]
    ws = {w["body"]: w for w in c["witnesses"]}
    raw = {b["body"]: b for b in c["rustc"]}
    copies = defaultdict(list)
    stats = Counter()
    cases = []
    reach = {}
    issues = []
    details = None
    for b, w in ws.items():
        for s, events, *_ in w["paths"]:
            for z in events:
                e = (
                    z["data"]
                    .get("Event", {})
                    .get("what", {})
                    .get("Transfer", {})
                    .get("Give")
                )
                if not e or e["method"] != "Copy":
                    continue
                dest = (
                    e["to"]["value"].get("Place")
                    if isinstance(e["to"]["value"], dict)
                    else None
                )
                if not dest or "Column" not in e["to"]["at"]:
                    continue
                _, to = e["to"]["at"]["Column"]
                copies[b, z["at"], to, dest["text"]].append(e["from"]["value"])
    for mid, i in c["marks"]["elements"]:
        mark = c["marks"]["list"][i]
        if mark["kind"] != "Dot":
            continue
        by_body = defaultdict(list)
        for p, (b, part) in enumerate(mark["reason"]["parts"]):
            for j, z in enumerate(part["causes"]):
                e = z["data"].get("Event", {})
                what = e.get("what", {})
                r = what.get("Store") or what.get("Transfer", {}).get("Result", {}).get(
                    "to", {}
                ).get("value")
                if not r:
                    continue
                origin = z.get("supplier", z["at"])
                dest = r.get("Into", {}).get("what", {}).get("text") or r.get(
                    "Copied", {}
                ).get("what", {}).get("text")
                kind = next(iter(r))
                if kind == "Into":
                    value = r[kind]["supply"]
                    kind = value if isinstance(value, str) else next(iter(value))
                by_body[b].append(
                    (origin, z["at"], kind, e, r, dest, p, j, z.get("piece"))
                )
        for b, rs in by_body.items():
            for origin, to, k, e, r, dest, p, j, piece in rs:
                stats["all " + k] += 1
                sources = copies[b, origin, to, dest]
                copy = sorted(set(s["text"] for s in sources))
                if not copy and k not in ("Copied", "Value"):
                    continue
                if b not in reach:
                    reach[b] = one_pass(ws[b])
                before = reach[b]
                other = [
                    (q, h)
                    for q, _, h, x, *_ in rs
                    if x["when"] == e["when"]
                    and q != origin
                    and not before(origin, origin, q)
                    and not before(q, q, origin)
                ]
                tag = (
                    k
                    + (" named" if copy else "")
                    + (" alternatives" if other else " single")
                )
                stats[tag] += 1
                possible = e["may"]
                if possible:
                    stats[tag + " possible"] += 1
                if copy:
                    loc = ws[b]["locations"][origin]
                    reads = [
                        evt["place"]
                        for evt in raw[b]["events"]
                        if evt["at"] == loc and evt["k"] == "Copy"
                    ]
                    if any(s.get("place") in reads for s in sources):
                        stats["confirmed copy"] += 1
                    else:
                        stats["review copy"] += 1
                link = mark["reason"]["parts"][p][1]["causes"][j].get("copied")
                if copy and not any(s.get("place") in reads for s in sources):
                    issues.append([mid, "projection", loc, reads, sources])
                if link:
                    if link["at"] != origin:
                        issues.append([mid, "source", origin, link])
                    loc = ws[b]["locations"][origin]
                    points = [
                        evt["place"]
                        for evt in raw[b]["events"]
                        if evt["at"] == loc and evt["k"] == "Copy"
                    ]
                    if not points:
                        issues.append([mid, "no Copy", loc])
                    if not copy:
                        target = r.get("Into", {}).get("what", {}).get("place")
                        if target in points:
                            stats["retained"] += 1
                        else:
                            issues.append(
                                [mid, "missing departure", loc, points, target]
                            )
                if not other and not possible and k != "Copied" and (not link or copy):
                    continue
                claims = [
                    cl
                    for n, cl in enumerate(page["claims"].get(mid, []))
                    if [p, j] in c["steps"][str(i)][n]
                ]
                if (possible and copy) or k == "Copied":
                    if details is None:
                        details = {
                            e.get("data-rv-id"): json.loads(e.get("data-rv-details"))[
                                "items"
                            ]
                            for e in fromstring(page["timeline_panel"]).iter()
                            if e.get("data-rv-details")
                        }
                    texts = [
                        item["text"]
                        for item, ns in zip(
                            details[mid], c["bullets"][str(i)], strict=True
                        )
                        if any([p, j] in c["steps"][str(i)][n] for n in ns)
                    ]
                    if not named(r, claims, texts, sources, possible):
                        issues.append(
                            [mid, "named", copy, origin, to, possible, k, texts]
                        )
                    else:
                        stats["named"] += 1
                        for tag, wrong in [
                            ("flag", (r, claims, texts, sources, not possible)),
                            ("value", (r, claims, texts, [], possible)),
                            ("claim", (r, [], texts, sources, possible)),
                            (
                                "caption",
                                (
                                    r,
                                    claims,
                                    [t.replace("copied", "moved") for t in texts],
                                    sources,
                                    possible,
                                ),
                            ),
                        ]:
                            assert not named(*wrong)
                            stats["refused " + tag] += 1
                cases.append(
                    dict(
                        mid=mid,
                        origin=origin,
                        to=to,
                        kind=k,
                        dest=dest,
                        copy=copy,
                        other=other,
                        possible=possible,
                        claims=claims,
                        piece=piece,
                    )
                )
    hidden = c["hidden"].get("SameReference", 0)
    if stats["retained"] != hidden:
        issues.append(["omissions", stats["retained"], hidden])
    return stats, cases, issues


def run(root):
    stats = Counter()
    groups = {}
    errors = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        names = json.load(open(root / "sources.json"))
        paths = (root / "pages" / (key + ".json.gz") for key in names)
        for k, (counts, marks, issues) in zip(
            names, pool.map(inspect, paths, chunksize=8), strict=True
        ):
            stats.update(counts)
            if issues:
                errors[k] = issues
            if marks:
                groups[k] = marks
    print(root.name, len(groups), len(errors), stats, flush=True)
    (root / "receipt-sources.json").write_text(
        json.dumps(
            dict(stats=stats, errors=errors, cases=groups), ensure_ascii=False, indent=1
        )
        + "\n"
    )

    return sum(map(len, errors.values()))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pages", nargs="+", type=Path)
    cli.add_argument("--baseline", action="store_true")
    args = cli.parse_args()
    errors = sum(map(run, args.pages))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} discrepancies")
