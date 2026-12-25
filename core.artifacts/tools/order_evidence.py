"""Check the changed spans and apparent reversals reported by claim_order.py.

For each move of a span, require the same body, certificate, mark and
compiler point as before. Check that the new range belongs to the
written binding, argument or arm. For an end shown before its issue,
require that the end dominates the issue, and a return path to the end
exists. Keep the original counts separately.
"""

import argparse
import gzip
import json
import os
import sys
from collections import Counter, defaultdict, deque
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from claim_order import encode, expanded, orders


def inside(outer, span):
    return bool(span and outer and outer[0] <= span[0] < span[1] <= outer[1])


def issued(w, raw, n):
    origin = next(x["at"] for x in raw["loans"] if x["loan"] == n)
    return w["locations"].index(origin)


def path(edges, start, end, excluding=None):
    prev = {}
    todo = deque([(start, None)])
    while todo:
        n, p = todo.popleft()
        if n in prev or n == excluding:
            continue
        prev[n] = p
        if n == end:
            result = []
            while n is not None:
                result.append(n)
                n = prev[n]
            return result[::-1]
        todo.extend((m, n) for m in edges[n])
    return []


def proof(w, raw, loan, why):
    """Must pass through this *edge* before issuing the loan.

    Split the release edge with a private vertex for the reachability
    check so that a second predecessor can't prove the wrong claim.
    """
    made = issued(w, raw, loan)
    cert = w["releases"][why["fact"]["End"]]
    way = cert["edge"]
    if way is None or cert["loan"] != loan or way != why["way"]:
        return None
    u, v = w["edges"][way]
    if [u, v] != [cert["from"], cert["to"]] or v != why["at"]:
        return None
    edges = defaultdict(list)
    for i, (x, y) in enumerate(w["edges"]):
        if way != i:
            edges[x].append(y)
    at = len(w["locations"])
    edges[u].append(at)
    edges[at].append(v)
    first = path(edges, 0, at, made)
    next_issue = path(edges, at, made)
    previous = path(edges, made, at)
    if not (first and next_issue and previous):
        return None
    if path(edges, 0, made, at):
        return None
    return dict(
        made=made, way=way, split=at, first=first, into=next_issue, repeat=previous
    )


def location(w, raw, before, now, source):
    point = now["at"]
    f = now["fact"]
    span = now.get("piece")
    old = before.get("piece")
    if not old or not span:
        return "error unplaced", []
    at = w["places"][point][0]
    if now.get("entering"):
        edge = now["way"]
        u, v = w["edges"][edge]
        selected = [i for i in w["edge_arms"][edge] if i not in w["decisions"][u][1]]
        if not selected or point != v or "End" not in f:
            return "error entry", []
        a = selected[-1]
        decision, arm, match = w["tests"][a]
        release = w["releases"][f["End"]]
        proof = [arm, decision, at, edge, match]
        if (
            w["arms"][a]["lane"] is not None
            or not inside(arm, span)
            or [u, v] != [release["from"], release["to"]]
        ):
            return "error arm", proof
        if span == at or span == arm or (match and span == match[0]):
            return "entrance", proof
        if span in w["ranges"]:
            if any(inside(arm, t) and t[1] <= span[0] for t in w["ranges"]):
                return "error later statement", proof
            return "arm statement", proof
        return "error missing in arm", proof
    if "End" in f:
        n = w["releases"][f["End"]]["loan"]
        start = issued(w, raw, n)
        origin = w["places"][start][0]
        detail = [n, start, at, origin]
        if (
            inside(span, at)
            and inside(span, origin)
            and at[1] <= origin[0]
            and b"=" in source[at[1] : origin[0]]
        ):
            return "binding", detail
        return "error binding", detail
    token = (now.get("sign") or {}).get("token")
    lend = now["data"].get("Event", {}).get("what", {}).get("Transfer", {}).get("Lend")
    detail = [at, token]
    if (
        lend
        and inside(old, span)
        and inside(old, token)
        and token[1] <= span[0]
        and span == at
    ):
        duration = lend["duration"]
        if isinstance(duration, dict) and duration["Borrow"]["then"] != "OnlyHere":
            return "borrowed argument", detail
    return "error other change", detail


def check(pair):
    prev, curr, src = pair
    left = json.load(gzip.open(prev))
    page = json.load(gzip.open(curr))
    key = curr.name[:-8]
    source = (
        Path(src).read_bytes().removeprefix(b"\xef\xbb\xbf").replace(b"\r\n", b"\n")
    )
    counts = Counter(pages=1)
    changes = []

    def note(kind, *detail):
        counts[kind] += 1
        changes.append([key, kind, *detail])

    if left["checks"]["rustc"] != page["checks"]["rustc"]:
        note("error rustc")
    if left["code_panel"] != page["code_panel"]:
        note("error source")
    raw = {b["body"]: b for b in page["checks"]["rustc"]}
    ws = {b["body"]: b for b in page["checks"]["witnesses"]}

    def inputs(body, label, was, now):
        for r, q in zip(was, now, strict=True):
            if r == q:
                continue
            status, why = location(ws[body], raw[body], r, q, source)
            # The continuing restriction of an argument has to
            # agree with the actual issue on this very same mark.
            hold = q["data"].get("Event", {}).get("what", {}).get("UntilDrop")
            if hold and status == "error other change":
                for a, b in zip(was, now, strict=True):
                    lend = (
                        b["data"]
                        .get("Event", {})
                        .get("what", {})
                        .get("Transfer", {})
                        .get("Lend")
                    )
                    match = ("fact", "at", "way", "arms", "piece", "sign")
                    if (
                        lend
                        and lend["from"]["value"] == hold["loan"]
                        and all(q.get(k) == b.get(k) for k in match)
                        and all(r.get(k) == a.get(k) for k in match)
                        and location(ws[body], raw[body], a, b, source)[0]
                        == "borrowed argument"
                    ):
                        status = "until drop"
                        break
            tag = (
                status
                if isinstance(label, int) or status.startswith("error")
                else "path " + status
            )
            note(tag, body, label, r.get("piece"), q.get("piece"), q["fact"], why)
        # Only the checked fields are projected here. Test the
        # complete normalized records for equality in the caller.
        for r, q in zip(was, now, strict=True):
            for field in ("piece", "entering"):
                if field in q:
                    r[field] = q[field]

    for before, after in zip(
        left["checks"]["witnesses"], page["checks"]["witnesses"], strict=True
    ):
        if before == after:
            continue
        body = after["body"]
        for (k, rows, _, _), (j, latest, _, _) in zip(
            before["paths"], after["paths"], strict=True
        ):
            if rows != latest:
                inputs(body, "path " + str(j), rows, latest)
        if before != after:
            note(
                "error witnesses",
                body,
                [
                    k
                    for k in before.keys() | after.keys()
                    if before.get(k) != after.get(k)
                ],
            )
    a = left["checks"]["marks"]
    b = page["checks"]["marks"]
    if a["elements"] != b["elements"]:
        note("error identities")
    for j, (old, new) in enumerate(zip(a["list"], b["list"], strict=True)):
        counts["checked marks"] += 1
        if new == old:
            continue
        for (body, part), (before, original) in zip(
            new["reason"]["parts"], old["reason"]["parts"], strict=True
        ):
            assert before == body
            inputs(body, j, original["causes"], part["causes"])
        if new != old:
            note("error changed proof", j)
    assert page["claims"].keys() == left["claims"].keys()
    refs = dict(b["elements"])
    for mid, items in page["claims"].items():
        counts["checked captions"] += 1
        if items != left["claims"][mid] and expanded(items) != expanded(
            left["claims"][mid]
        ):
            note("error claim", mid)
        for kind, n, i, j in orders(items):
            counts["paired " + kind] += 1
            if i <= j:
                continue
            hits = []
            for body, part in b["list"][refs[mid]]["reason"]["parts"]:
                w = ws[body]
                for c in part["causes"]:
                    fact = c["fact"]
                    if not isinstance(fact, dict) or "End" not in fact:
                        continue
                    if w["releases"][fact["End"]]["loan"] != n:
                        continue
                    hits.append(proof(w, raw[body], n, c))
            note(
                "earlier pass" if hits and all(hits) else "error reversed", mid, n, hits
            )
    return counts, changes


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "out"):
        p.add_argument(name, type=Path)
    args = p.parse_args()
    files = sorted((args.after / "pages").glob("*.json.gz"))
    src = json.loads((args.after / "sources.json").read_text())
    assert src == json.loads((args.before / "sources.json").read_text())
    pairs = [(args.before / "pages" / f.name, f, src[f.name[:-8]]) for f in files]
    assert len(pairs) == len(src)
    c, programs = Counter(), Counter()
    args.out.mkdir(exist_ok=True, parents=True)
    with ProcessPoolExecutor(
        int(os.environ["STEVEDORE_THREADS"])
    ) as pool, gzip.GzipFile(
        args.out / "order-evidence.jsonl.gz", "wb", mtime=0
    ) as out:
        for local, records in pool.map(check, pairs, chunksize=4):
            c.update(local)
            programs.update(local.keys())
            for r in records:
                out.write((encode(r) + "\n").encode())
    result = {k: [v, programs[k]] for k, v in sorted(c.items())}
    print(args.after.name, result, flush=True)
    (args.out / "order-evidence.json").write_text(json.dumps(result, indent=2) + "\n")
    assert pairs and not any(k.startswith("error") for k in c)


if __name__ == "__main__":
    main()
