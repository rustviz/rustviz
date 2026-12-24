"""Go from elaborated MIR to the actual SVG, including every unpaired drop.

The starting list comes from rustc_events, an independent lowering. A
block number alone is not a match. Require the origin, place, entrance
and surviving cleanup fact as well as a destruction caption on the mark.
Keep drops in the unwind partition, non-glue drops, hidden bodies, absent
inputs and unresolved projections in the totals, never count them as said.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree
import gzip, json, sys, os, html

root = Path(sys.argv[1])


def mandatory(graph, start, goal):
    """Does every normal way out go through this owner's actual call?"""
    good = {goal}
    while True:
        new = {
            i
            for i, b in graph.items()
            if i not in good
            and (targets := {j for j in b["targets"] if j in graph})
            and targets <= good
        }
        if not new:
            return start in good
        good |= new


def impossible(graph, target, slot, scope):
    """Replay compiler tag tests for *one* subject and its own flags.

    The set at a block contains every (current discriminant, assigned
    flag vector) arriving there. Start unknown, forget the corresponding
    component on every write, take every program choice. Only trust an
    exhaustively listed enum and tags of the same unaliased whole local.
    Rustc's own event dump supplies the tests and transitions. No product
    frequency, drop map or path feasibility enters this proof.
    """
    if not graph or "writes" not in graph[0] or slot["projection"]:
        return
    local = slot["local"]
    tags = set()
    flags = set()
    for q in graph.values():
        if local in q["alias"]:
            return
        dispatch = q.get("dispatch")
        if dispatch and dispatch["subject"] == slot:
            tags.update(t["tag"] for t in dispatch["tags"])
        if q["at"] == scope and q.get("flag"):
            flags.add(q["flag"]["local"])
    if not tags or len(flags) > 10:
        return
    keys = {k: i for i, k in enumerate(sorted(flags))}
    agenda = [(0, t, (None,) * len(keys)) for t in tags]
    seen = set()
    blocked = set()
    tested = set()
    while agenda:
        state = agenda.pop()
        if state in seen:
            continue
        seen.add(state)
        if len(seen) > 150000:
            return
        i, tag, bits = state
        if i == target:
            return
        if i not in graph:
            continue
        d = graph[i]
        possible = {tag}
        values = list(bits)
        for var, update in d["writes"]:
            if var == local:
                possible = tags
            if var in keys:
                values[keys[var]] = update
        flag = d.get("flag")
        select = d.get("select")
        for t in possible:
            exits = d["targets"]
            if select and select[0] == local:
                selected = dict(select[1]).get(t, select[2])
                tested.add(i)
                blocked.update((i, j) for j in exits if j != selected)
                exits = [selected]
            if flag and flag["local"] in keys:
                idx = keys[flag["local"]]
                tested.add(i)
                for bit, dest in [(True, "on"), (False, "off")]:
                    if values[idx] is not None and values[idx] != bit:
                        blocked.add((i, flag[dest]))
                        continue
                    fork = values.copy()
                    fork[idx] = bit
                    agenda.append((flag[dest], t, tuple(fork)))
            else:
                agenda.extend((j, t, tuple(values)) for j in exits)
    if not blocked:
        return
    return [len(seen), sorted(tested), sorted(blocked), sorted(flags), sorted(tags)]


def origin(r):
    at = r["at"]
    return None if at is None else tuple(at)


def actual(b, r):
    q = r["place"]
    saved = r.get("saved")
    if saved and q["projection"] == [
        "deref",
        {"downcast": saved["state"]},
        {"field": saved["field"]},
    ]:
        return {"local": saved["local"], "projection": []}
    if r.get("pointer"):
        return r["pointer"]["place"]
    if (
        r.get("environment") is not None
        and q["projection"][:1] == ["deref"]
        and len(q["projection"]) >= 2
    ):
        frame = b["vars"][1].get("frame") or {}
        field = q["projection"][1]
        if (
            frame.get("body") == b["body"]
            and r["environment"]
            == [b["body"], field.get("field") if isinstance(field, dict) else None]
            and isinstance(field, dict)
            and field.get("field") in frame["resources"]
        ):
            dest = {"local": 1, "projection": q["projection"][1:]}
            if any(z["place"] == dest for z in b["vars"][1].get("names", [])):
                return dest
    return q


def within(parent, child):
    return (
        parent["local"] == child["local"]
        and child["projection"][: len(parent["projection"])] == parent["projection"]
    )


def owned(parent, child):
    return within(parent, child) and child["projection"][len(parent["projection"]) :][
        :1
    ] == ["deref"]


def kind(b, q):
    n = q["local"]
    if n >= len(b["vars"]):
        return "generated during lowering"
    v = b["vars"][n]
    if n == 0:
        return "return place"
    if n == 1 and b["kind"] in ("Closure", "Coroutine"):
        return "environment"
    if not (v.get("names") or v.get("user") or v.get("arg")):
        return "temporary"
    if q["projection"]:
        return "projection"
    return "argument" if v["arg"] else "local"


def caption(what, claims, text):
    if "dropped" not in text:
        return False
    for item in claims:
        c = item["claim"]
        if what == "IfPresent" and c == "DroppedIfThere":
            return True
        if not isinstance(what, dict) or not isinstance(c, dict):
            continue
        if "Dropped" in what and what["Dropped"] == c.get("ItsDropped"):
            return True
        if "Old" in what and what["Old"]["of"] == c.get("OldDropped", {}).get("of"):
            return True
    return False


def drawn(q):
    marks = q["checks"]["marks"]
    ids = dict(marks["elements"])
    facts = defaultdict(list)
    for tag in ElementTree.fromstring(q["timeline_panel"]).iter():
        mid = tag.get("data-rv-id")
        if mid not in ids:
            continue
        m = marks["list"][ids[mid]]
        if m["kind"] != "Dot":
            continue
        for b, group in m["reason"]["parts"]:
            for c in group["causes"]:
                member = "Member" in c["fact"]
                if not member and "Cleanup" not in c["fact"]:
                    continue
                i = c["fact"]["Member" if member else "Cleanup"]
                event = c["data"]["Event"]["what"]
                what = event["Leaves"]["then"] if "Leaves" in event else event["Destruction"]
                if member:
                    part = what["Part"]
                    table = next(t for t in q["checks"]["witnesses"] if t["body"] == b)
                    cleanup = table["cleanup"][i]
                    assert cleanup["member"] and cleanup["place"] == part["of"]["place"]
                    assert cleanup["frequency"] != "Never" and not cleanup["replaced"]
                    conditional = cleanup["frequency"] == "Sometimes" or c["data"]["Event"]["may"]
                    assert (part["frequency"] == "Conditional") == conditional
                    what = "IfPresent" if conditional else {"Dropped": {"noun": part["noun"]}}
                claims = q["claims"].get(mid, [])
                text = html.unescape(tag.get("data-tooltip-text", ""))
                if member and c["fact"] in group.get("omitted", []):
                    assert c["data"]["Event"]["may"] and cleanup["in_parts"]
                    assert cleanup["place"] not in m["on"]["Column"]["places"]
                    facts[b, i].append((mid, c["at"], m["on"]["Column"]["places"], None))
                    continue
                proof = caption(what, claims, text)
                if proof:
                    assert not caption(what, [], text)
                    assert not caption(what, claims, "")
                facts[b, i].append((mid, c["at"], m["on"]["Column"]["places"], proof))
    return facts


def check(key):
    q = json.load(gzip.open(root / "pages" / (key + ".json.gz")))
    marks = drawn(q)
    data = q["checks"]
    tables = {t["body"]: t for t in data["witnesses"]}
    stats = Counter()
    issues = []
    records = []
    for b in data["rustc"]:
        n = b["body"]
        table = tables.get(n)
        index = defaultdict(list)
        if table:
            for i, c in enumerate(table["cleanup"]):
                for bb in c["blocks"]:
                    index[bb].append((i, c))
        omitted = {
            k["Cleanup"]: why
            for k, why in (table or {}).get("gap_table", {}).get("omitted", [])
            if "Cleanup" in k
        }
        for k, why in (table or {}).get("gap_table", {}).get("omitted", []):
            if "Member" not in k:
                continue
            i = k["Member"]
            effect = table["cleanup"][i]
            assert effect["member"] and effect["place"]["projection"]
            if why == "ConditionalPart":
                assert effect["frequency"] == "Sometimes" and effect["in_parts"] and not effect["replaced"]
                assert not any(e[3] for e in marks[n, i])
                stats["conditional part without column"] += 1
            omitted[i] = why
        graph = {z["bb"]: z for z in b["runtime_graph"] if not z["cleanup"]}
        boxes = defaultdict(list)
        for z in b["runtime_graph"]:
            if not z["cleanup"] and z["box"]:
                boxes[origin(z)].append((z["bb"], actual(b, z["box"])))
        raw = [(z, "Drop", z["runtime"][0]) for z in b["runtime"]]
        raw += [
            (
                dict(z["box"], at=z["at"], cleanup=z["cleanup"], glue=True),
                "Box",
                z["bb"],
            )
            for z in b["runtime_graph"]
            if z["box"]
        ]
        for z, op, bb in raw:
            stats["all " + op] += 1
            if z["cleanup"]:
                stats["unwind " + op] += 1
                continue
            if not z["glue"]:
                stats["no drop glue"] += 1
                continue
            a = origin(z)
            target = actual(b, z)
            k = kind(b, target)
            stats["normal " + op] += 1
            stats["place " + k] += 1
            site = b["sites"].get(f"bb{a[0]}[{a[1]}]", {}) if a else {}
            controls = []
            if table:
                # A Box cleanup can cover its contents. Require a distinct,
                # actual destructor call on that exact owner at this location.
                candidates = [(bb, target, "exact")]
                candidates.extend(
                    (other, parent, "in owner")
                    for other, parent in boxes[a]
                    if owned(parent, target) and mandatory(graph, bb, other)
                )
                for block, place, how in candidates:
                    for i, c in index[block]:
                        if (
                            origin(z) != tuple(table["locations"][c["at"]])
                            or c["place"] != place
                        ):
                            continue
                        if c["destructor"] != (op == "Box" or how == "in owner"):
                            continue
                        ids = []
                        for mid, instruction, places, ok in marks.get((n, i), ()):
                            if instruction != c["at"] or not any(
                                within(p, place) for p in places
                            ):
                                continue
                            if ok:
                                ids.append(mid)
                        values = [v for _, v in c["inputs"]]
                        if (
                            c["frequency"] == "Never"
                            and values
                            and all(not v["present"] for v in values)
                        ):
                            result = "no arriving value"
                        elif ids:
                            result = "said"
                            assert not any(
                                within(p, dict(place, local=-1))
                                for _, _, places, _ in marks[n, i]
                                for p in places
                            )
                        elif any(k is None for _,_,_,k in marks.get((n,i),())):
                            result = "hidden conditional part"
                            stats["conditional part on shared exit"] += 1
                        elif omitted.get(i) == "ConditionalPart":
                            result = "hidden conditional part"
                        elif marks.get((n, i)):
                            result = "mark without explanation"
                        else:
                            result = "missing mark"
                        controls.append(
                            [i, how, result, ids, c["frequency"], c["jump"]]
                        )
            if not table:
                label = "hidden owner" if b.get("hidden_owner") else "no body"
            elif not controls:
                label = "no matching occurrence"
            else:
                results = {v[2] for v in controls}
                if results == {"no arriving value"}:
                    label = "no arriving value"
                elif results <= {"said", "no arriving value"}:
                    label = "said"
                elif results <= {"said", "hidden conditional part", "no arriving value"}:
                    label = "hidden conditional part"
                elif "said" in results:
                    label = "some entrances only"
                elif "mark without explanation" in results:
                    label = "mark without explanation"
                else:
                    label = "missing mark"
            witness = None
            if label == "missing mark":
                why = [omitted.get(x[0]) for x in controls]
                lowered = set(site.get("lowering", [])) & {
                    "Desugaring(ForLoop)",
                    "Desugaring(TryBlock)",
                    "Desugaring(QuestionMark)",
                    "Desugaring(Await)",
                }
                if all(r == "Desugared" for r in why) and lowered:
                    label = "hidden " + "/".join(sorted(lowered))
                    witness = why
                elif all(x[4] == "Never" for x in controls):
                    witness = impossible(graph, bb, target, z["at"])
                    if witness:
                        label = "impossible variant"
                elif target["projection"][:1] == ["deref"] and all(
                    table["cleanup"][x[0]]["replaced"] for x in controls
                ):
                    label = "missing replacement through reference"
                    witness = why
            elif label == "mark without explanation":
                if all(table["cleanup"][x[0]]["replaced"] for x in controls):
                    label = "unspoken replacement " + "/".join(
                        sorted({x[4] for x in controls})
                    )
            entry = [n, bb, op, site.get("line"), target, k, label, controls]
            if witness:
                records.append([*entry, witness])
            else:
                records.append(entry)
            stats[label] += 1
            stats[label + " / " + k] += 1
            if label == "said":
                stats["rejected empty claim"] += 1
                stats["rejected empty hover"] += 1
                stats["rejected other place"] += 1
                if all(c[1] == "in owner" for c in controls):
                    stats["inside dropped owner"] += 1
                    stats["inside dropped owner / " + op] += 1
                elif z.get("environment"):
                    stats["in frame"] += 1
            else:
                local = str(target["local"])
                t = table or {}
                issues.append(
                    [
                        entry,
                        a,
                        b["name"],
                        z.get("type"),
                        b.get("hidden_owner"),
                        site,
                        t.get("temporaries", {}).get(local),
                        t.get("lifetimes", {}).get(local),
                    ]
                )
    return stats, records, issues


if __name__ == "__main__":
    files = sorted(json.loads((root / "sources.json").read_bytes()))
    counts = Counter()
    pages = Counter()
    records = {}
    issues = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for f, (c, r, i) in zip(
            files, pool.map(check, files, chunksize=8), strict=True
        ):
            counts.update(c)
            pages.update(c.keys())
            if r:
                records[f] = r
            if i:
                issues[f] = i
    report = {k: [n, pages[k]] for k, n in counts.most_common()}
    for suffix, source in (("records", records), ("issues", issues)):
        (root / ("drop-census-" + suffix + ".json.gz")).write_bytes(
            gzip.compress(
                json.dumps(source, ensure_ascii=False, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    (root / "drop-census.json").write_text(json.dumps(report, indent=1) + "\n")
    print(root.name, "reverse drops", {k: n for k, n in report.items() if "/" not in k})
