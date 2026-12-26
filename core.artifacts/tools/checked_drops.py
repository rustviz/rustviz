"""Can a value be absent on the borrow checker's way into a drop?

Check all incoming states of captured field endings, and replay raw move paths
on both graphs where a required instruction meets a possible hole. A claim
that names a field and a claim about a single unnamed survivor are different
questions. Only the second can use the other fields.
"""

import argparse, gzip, os, sys, json
from collections import Counter, defaultdict, deque
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from xml.etree.ElementTree import fromstring

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import within
from necessary_drops import captions


def paths(t, w, occ, places, graph):
    """Follow rustc's init and move records forward. Track entire subtrees.
    A move of any child invalidates a read of the root until that path
    is filled. Refilling one child leaves its siblings unchanged.
    """
    data = t["move_data"]
    locations = [x for _, x in data["paths"]]
    # An unmentioned field need not have its own move path. Its
    # parent initializes and moves it, its disjoint siblings do not.
    for p in places:
        if p not in locations:
            if not any(within(known, p) for known in locations):
                return []
            locations.append(p)
    groups = [{i for i, q in enumerate(locations) if within(p, q)} for p in places]
    bits = set.union(*groups)
    relevant = {
        i: {j for j in bits if within(p, locations[j])} for i, p in enumerate(locations)
    }
    initial = set()
    edits = defaultdict(list)
    for point, i, _ in data["moves"]:
        if relevant[i]:
            edits[tuple(point)].append((False, relevant[i]))
    for point, i, kind in data["inits"]:
        keys = relevant[i] if kind != "Shallow" else bits.intersection({i})
        if not keys:
            continue
        if type(point) == int:
            initial.update(keys)
        else:
            edits[tuple(point)].append((True, keys))
    arrive = []
    free = False
    for at, _ in occ["inputs"]:
        if "Before" in at:
            free = True
        if "Along" in at:
            arrive.append([w["locations"][i] for i in w["edges"][at["Along"]]])
    stop = w["locations"][occ["at"]]
    todo = deque([(0, frozenset(initial), free, [0])])
    seen = set()
    outcomes = {}
    while todo:
        b, init, passed, route = todo.popleft()
        key = (b, init, passed)
        if key in seen:
            continue
        seen.add(key)
        here = set(init)
        block = t["blocks"][b]
        for i in range(block["end"][1] + 1):
            if [b, i] == stop and passed:
                outcomes.setdefault(tuple(g.issubset(here) for g in groups), route)
                break
            for on, indices in edits.get((b, i), []):
                if on:
                    here.update(indices)
                else:
                    here.difference_update(indices)
            if [[b, i], [b, i + 1]] in arrive:
                passed = True
        else:
            for succ, _ in block[graph]:
                if t["blocks"][succ]["cleanup"]:
                    continue
                ok = passed or [block["end"], [succ, 0]] in arrive
                todo.append((succ, frozenset(here), ok, route + [succ]))
    return [[list(answer), route] for answer, route in sorted(outcomes.items())]


def alternatives(t, target):
    moves = [
        e
        for e in t["events"]
        if e["k"] == "Move" and e["place"]["local"] == target["local"]
    ]
    kinds = {e["type"] for e in moves if e["place"] == target}
    result = [target]
    for m in moves:
        p = m["place"]
        if (
            m["type"] in kinds
            and p not in result
            and all("field" in s for s in p["projection"])
        ):
            result.append(p)
    return result


def rate(inputs):
    if not any(v["present"] for v in inputs):
        return "absent"
    if any(v["absent"] for v in inputs):
        return "mixed"
    if any(v["partial"] for v in inputs):
        return "partial"
    return "whole"


def check(fields):
    """The certainty of an inherited field drop belongs to that field."""
    fate = fields["end"]["fate"]
    if type(fate) == dict:
        fate = fate.get("Drop", "moved")
    kind = rate(fields["inputs"])
    return (
        fate,
        kind,
        fate == "Always"
        and kind != "whole"
        or fate == "Conditional"
        and kind in ("whole", "absent"),
    )


def faults(row):
    issues = []
    if not row["checked"]:
        issues.append("no path")
    checked = {sum(x) for x, _ in row["checked"]}
    if row["joint"]:
        if checked != {1}:
            issues.append("remainder")
    elif checked != {0, 1}:
        issues.append("ownership")
    if row["claim"]["conditional"] == row["joint"]:
        issues.append("claim")
    text = " ".join(row["claim"]["text"])
    if not text or ("If " in text) == row["joint"]:
        issues.append("hover")
    return issues


def inspect(file):
    p = json.load(gzip.open(file))
    c = p["checks"]
    counts = Counter()
    rows = []
    fields = []
    bodies = {b["body"]: b for b in c["rustc"]}
    dots = None
    for w in c["witnesses"]:
        key = w["body"]
        t = bodies[key]
        for i, f in enumerate(w.get("field_ends", [])):
            fate, state, bad = check(f)
            counts["fields"] += 1
            counts["field " + fate + " " + state] += 1
            if bad or f["needs_drop"] and fate == "Scope" and state == "whole":
                counts["field error" if bad else "whole without field drop"] += 1
                fields.append([key, i, f])
        for i, occ in enumerate(w["cleanup"]):
            counts["occurrences"] += 1
            inputs = [v for _, v in occ["inputs"]]
            if occ["original"] != "Always":
                continue
            counts["compulsory instructions"] += 1
            state = rate(inputs)
            if state not in ("mixed", "partial"):
                continue
            counts["compulsory " + state] += 1
            if dots is None:
                dots = captions(p)
            for q in dots[key, i]:
                counts["linked " + state] += 1
                if occ["destructor"] and state == "partial":
                    counts["allocation"] += 1
                    continue
                place = occ["place"]
                joint = (
                    q["kind"] in ("ItsDropped", "DroppedIfThere")
                    and occ["in_parts"]
                    and occ["member"]
                )
                places = alternatives(t, place) if joint else [place]
                # The same claim may cover more than one normal
                # entrance to the written end. Include only the linked
                # occurrences of this exact place.
                supporting = [
                    (j, o)
                    for j, o in enumerate(w["cleanup"])
                    if o["place"] == place
                    and any(
                        item["mid"] == q["mid"] and item["j"] == q["j"]
                        for item in dots[key, j]
                    )
                ]

                def evidence(graph):
                    return [
                        [x, [j, *route]]
                        for j, o in supporting
                        for x, route in paths(t, w, o, places, graph)
                    ]

                info = dict(
                    body=key,
                    index=i,
                    place=place,
                    joint=joint,
                    places=places,
                    claim=q,
                    state=state,
                    checked=evidence("checked_targets"),
                    normal=evidence("targets"),
                )
                info["errors"] = faults(info)
                rows.append(info)
                counts["replayed"] += 1
                counts["claim error"] += bool(info["errors"])
                counts["joint"] += joint
                counts["normal still complete"] += {
                    sum(x) for x, _ in info["normal"]
                } == {1}
    return counts, rows, fields


def run(d):
    totals = Counter()
    cases = {}
    keys = sorted(json.loads((d / "sources.json").read_bytes()))
    files = [d / "pages" / (k + ".json.gz") for k in keys]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, (counts, records, fields) in zip(
            keys, pool.map(inspect, files, chunksize=8), strict=True
        ):
            totals.update(counts)
            if records or fields:
                cases[k] = dict(records=records, fields=fields)
    (d / "checked-drops.json").write_text(
        json.dumps(dict(stats=totals, cases=cases), indent=1) + "\n"
    )
    print(d, len(cases), dict(totals), flush=True)
    return totals["field error"] + totals["claim error"]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directories", nargs="+", type=Path)
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    errors = sum(map(run, args.directories))
    if errors and not args.baseline:
        raise SystemExit(f"{errors} ownership conflicts")
