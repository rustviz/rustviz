"""Recheck specific disagreements using places, MIR instructions and SVG IDs.

This is separate from the two raw readers. A match always includes compiler
evidence outside the mark being checked. Emit unresolved cases without
changing a raw count or verdict. Usage: reader_marks.py PAGES OUT [v2]
"""

from collections import Counter, defaultdict
import gzip, html, json, re, sys
from pathlib import Path
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
from drop_census import actual, origin


def check_route(raw, w, path, place, method):
    # Carry the exact projection through a tuple, including its field index.
    # Each successive MIR operand has to be the previous output.
    key = place
    steps = []
    for i, n in enumerate(path):
        pos = w["locations"][n]
        items = [v for v in raw["events"] if v["at"] == pos]
        writes = [v for v in items if v["k"] == "Assignment"]
        reads = [v for v in items if v["k"] in ("Copy", "Move")]
        if len(writes) != 1:
            return
        hits = [
            j
            for j, v in enumerate(reads)
            if v["place"] == key and (i or v["k"] == method)
        ]
        if len(hits) != 1:
            return
        j = hits[0]
        write = writes[0]
        key = write["place"]
        if write["op"] == "Aggregate":
            ag = write["aggregate"]
            if ag["kind"] != "tuple" or ag["constants"] or ag["arity"] != len(reads):
                return
            key = dict(key, projection=key["projection"] + [dict(field=j)])
        elif write["op"] != "Use" or len(reads) != 1:
            return
        steps.append([pos, reads[j]["k"], reads[j]["place"], key])
    if key == place:
        return steps


def self_transfer(d, m, mid, text):
    for b, r in reasons(m):
        move = event(r).get("Transfer", {}).get("Give")
        if not move or "Place" not in move["to"]["value"]:
            continue
        place = move["from"]["value"].get("place")
        if not place or move["to"]["value"]["Place"].get("place") != place:
            continue
        if not any(
            claim.get("what", {}).get("place") == place
            and claim.get("to", {}).get("Place", claim.get("to", {})).get("place")
            == place
            for tag, claim in claims(d, mid)
            if tag in ("Moves", "CopiedTo")
        ):
            continue
        n = r["fact"]["Access"]["at"]
        dest = move["to"]["at"]["Column"][1]
        w, b = body(d, b)
        for path in w["routes"] + [[n, dest] if n != dest else [n]]:
            if path[0] != n or path[-1] != dest:
                continue
            proof = check_route(b, w, path, place, move["method"])
            if proof:
                assert not check_route(
                    b, w, path, dict(place, local=-1), move["method"]
                )
                return dict(body=b["body"], steps=proof)


def claims(d, mid):
    for row in d["claims"].get(mid, []):
        if isinstance(row["claim"], dict):
            yield from row["claim"].items()


def event(r):
    return r["data"].get("Event", {}).get("what", {})


def reasons(m):
    for n, g in m["reason"]["parts"]:
        for r in g["causes"]:
            yield n, r


def body(d, n):
    c = d["checks"]
    return tuple(
        next(z for z in c[k] if z["body"] == n) for k in ("witnesses", "rustc")
    )


def visible_end(d, m, mid, text):
    idx = d["checks"]["marks"]
    for n, r in reasons(m):
        f = r["data"].get("State", {}).get("Here", {}).get("Lent")
        if not f or not f.get("line"):
            continue
        loan = f["loan"]
        w, raw = body(d, n)
        for key, num in idx["elements"]:
            if not text.get(key) or f"@L{f['line']}:dot:" not in key:
                continue
            if not any(
                loan["loan"] in v["loans"] and loan["what"] in v["of"]
                for k, v in claims(d, key)
                if k == "BorrowEnds"
            ):
                continue
            for b, e in reasons(idx["list"][num]):
                if b != n or "End" not in e["fact"]:
                    continue
                release = w["releases"][e["fact"]["End"]]
                if release["loan"] != loan["loan"] or release["to"] is None:
                    continue
                a, z = w["locations"][release["from"]], w["locations"][release["to"]]
                for item in raw["events"]:
                    if (
                        item["k"] == "LoanEnd"
                        and not item["imaginary"]
                        and item["loan"] == loan["loan"]
                        and item["at"] == a
                        and item["successor"] == z
                    ):
                        return dict(
                            loan=loan, body=b, edge=[a, z], dot=key, words=text[key]
                        )


def distinct_drops(d, m, mid, text):
    # Distinguish the token that names a variable from a field, index,
    # rest slice or variant of that same variable.
    parts = {}
    roots = {}
    for n, r in reasons(m):
        leave = event(r).get("Leaves")
        if not leave:
            continue
        p = leave["what"].get("place")
        if not p:
            return
        group = (n, json.dumps(p, sort_keys=True), r["data"]["Event"]["when"])
        v = [leave["then"], r["data"]["Event"]["may"]]
        if group in parts and parts[group]["effect"] != v:
            return
        w, raw = body(d, n)
        evidence = None
        if "Cleanup" in r["fact"]:
            end = w["cleanup"][r["fact"]["Cleanup"]]
            if end["place"] != p:
                return
            blocks = [
                item["runtime"]
                for item in raw["runtime"]
                if not item["cleanup"]
                and item["runtime"][0] in end["blocks"]
                and item["at"] == w["locations"][end["at"]]
                and actual(raw, item) == p
            ]
            if not blocks:
                return
            evidence = dict(blocks=blocks, frequency=end["frequency"])
        elif leave["then"] != "None":
            # StorageDead shares the disposition of the Drop on its way.
            loc = w["locations"][r["at"]]
            if not any(
                item["at"] == loc and item.get("place") == p and item["k"] == "ScopeEnd"
                for item in raw["events"]
            ):
                return
            roots[group] = loc
        proof = evidence or parts.get(group, {}).get("proof")
        parts[group] = dict(place=p, effect=v, proof=proof)
    for group, loc in roots.items():
        if not parts[group]["proof"]:
            return
        parts[group]["storage_dead"] = loc
    if len(parts) > 1 and any(t["proof"] for t in parts.values()):
        if len({(n, key) for n, key, _ in parts}) == len(parts):
            return list(parts.values())


def old_value(d, m, mid, text):
    for first, second in zip(d["claims"][mid], d["claims"][mid][1:]):
        claim = second["claim"]
        if not (
            first.get("may")
            and second.get("may")
            and "OldDropped" in claim
            and any(
                k in first["claim"] for k in ("ChangesThrough", "Changes", "GetsNew")
            )
        ):
            continue
        value = claim["OldDropped"]["of"]["place"]
        for n, r in reasons(m):
            if "Cleanup" not in r["fact"]:
                continue
            w, raw = body(d, n)
            site = w["locations"][r["at"]]
            for e in raw["events"]:
                if (
                    e["k"] != "DropSite"
                    or not e["replace"]
                    or e["place"] != value
                    or e["at"] != site
                ):
                    continue
                for b, t in reasons(m):
                    if b != n or not t["data"].get("Event", {}).get("may"):
                        continue
                    if w["locations"][t["at"]] != e["normal"]:
                        continue
                    if any(
                        z["at"] == e["normal"]
                        and z["k"] == "Assignment"
                        and z["place"] == value
                        for z in raw["events"]
                    ):
                        return dict(
                            body=n, drop=site, assignment=e["normal"], place=value
                        )


def projected_type(d, m, mid, text):
    # A payload and its container have different types on the same
    # dot. Require the complete path and the exact runtime instruction.
    for n, r in reasons(m):
        if "Member" not in r["fact"]:
            continue
        w, b = body(d, n)
        z = w["cleanup"][r["fact"]["Member"]]
        place = z["place"]
        if not z["member"] or not place["projection"] or z["whole"] == place:
            continue
        part = event(r).get("Destruction", {}).get("Part")
        if not part or part["of"]["place"] != place or part["frequency"] != "Always":
            continue
        noun = part["noun"]
        if not any(k == "ItsDropped" and v["noun"] == noun for k, v in claims(d, mid)):
            continue
        if not any(
            k == "OutOfScope" and v["what"]["place"] == z["whole"]
            for k, v in claims(d, mid)
        ):
            continue
        if z["at"] != r["at"]:
            continue
        for item in b["runtime"]:
            if item["cleanup"] or not item["glue"]:
                continue
            if (
                item["runtime"][0] not in z["blocks"]
                or item["at"] != w["locations"][r["at"]]
            ):
                continue
            if actual(b, item) != place:
                continue
            # Rustc renders nested types with standard library paths.
            ty = re.sub(
                r"\b(?:std|alloc|core)::(?:[a-z_][a-z_0-9]*::)*", "", item["type"]
            )
            if ty != noun:
                continue
            return dict(
                body=n,
                root=z["whole"],
                place=place,
                ty=item["type"],
                site=item["at"],
                block=item["runtime"],
            )
        # A direct call of Drop::drop for a Box has no glue record.
        # Keep it open here. The inserted type checks in scope_controls
        # and the exact receiver in drop_paths provide separate evidence.
    for n, r in reasons(m):
        if "Cleanup" not in r["fact"]:
            continue
        w, b = body(d, n)
        z = w["cleanup"][r["fact"]["Cleanup"]]
        place = z["place"]
        if not place["projection"] or z["whole"] == place:
            continue
        exit = event(r).get("Leaves", {})
        if exit.get("what", {}).get("place") != place or "Dropped" not in exit["then"]:
            continue
        noun = exit["then"]["Dropped"]["noun"]
        if not any(k == "ItsDropped" and v["noun"] == noun for k, v in claims(d, mid)):
            continue
        for item in b["runtime"]:
            if item["cleanup"] or not item["glue"]:
                continue
            if (
                item["runtime"][0] not in z["blocks"]
                or item["at"] != w["locations"][z["at"]]
            ):
                continue
            if actual(b, item) != place or item["type"].split("::")[-1] != noun:
                continue
            return dict(
                body=n,
                root=z["whole"],
                place=place,
                ty=item["type"],
                site=item["at"],
                block=item["runtime"],
            )


def capture_member(d, m, mid, text):
    # The receiver of an owning closure can have a column of its own.
    # Its projected fields have exactly the captured bindings' names.
    for n, r in reasons(m):
        if "Line" not in r["fact"]:
            continue
        w, b = body(d, n)
        val = r["data"].get("State")
        if not isinstance(val, dict):
            continue
        loan = val.get("Here", {}).get("Lent", {}).get("loan")
        if not loan or "loan" not in loan:
            continue
        bound = loan["what"]
        if b["kind"] != "Closure" or r["fact"]["Line"][0] != 1:
            continue
        place = bound["place"]
        if place["local"] != 1 or not place["projection"]:
            continue
        if not any(
            e["place"] == place and e["loan"] == loan["loan"] for e in b["loans"]
        ):
            continue
        for name in b["vars"][1].get("names", []):
            if name["place"] != place or name["name"] != re.sub(
                "[₀-₉]+", "", bound["text"]
            ):
                continue
            return dict(body=b["name"], receiver=1, loan=loan["loan"], field=name)


def capture_mode(d, m, mid, text):
    for n, r in reasons(m):
        passage = event(r).get("Transfer", {}).get("Lend")
        if not passage:
            continue
        loan = passage["from"]["value"]
        w, b = body(d, n)
        p = loan["what"]["place"]
        if loan["how"] != "Mutable" or b["vars"][p["local"]]["mutable"]:
            continue
        for z in b["loans"]:
            if (
                z["at"] == w["locations"][r["at"]]
                and z["place"] == p
                and z["loan"] == loan.get("loan")
                and z["kind"] == "Mut { kind: ClosureCapture }"
            ):
                return dict(body=n, loan=z, binding=b["vars"][p["local"]].get("names"))


checks = {
    "type_rustc_mismatch": projected_type,
    "agree_header_mut": capture_mode,
    "agree_column_subject": capture_member,
    "hover_self_transfer": self_transfer,
    "story_until_no_end": visible_end,
    "hover_contradict_drop": distinct_drops,
    "hover_dangling_if_it_does": old_value,
}

if __name__ == "__main__":
    root, out = map(Path, sys.argv[1:3])
    reader = "reader2" if "v2" in sys.argv else "reader"
    records = []
    stats = Counter()
    for line in (root / (reader + "-findings.jsonl")).open():
        q = json.loads(line)
        rule = q["rule"]
        if rule == "agree_column_subject" and not q["mark"].startswith(
            "the_temporary_"
        ):
            continue
        if rule not in checks:
            continue
        d = json.load(gzip.open(root / "pages" / (q["program"] + ".json.gz")))
        mid = q["mark"]
        idx = d["checks"]["marks"]
        m = idx["list"][dict(idx["elements"])[mid]]
        text = {
            z.get("data-rv-id"): html.unescape(z.get("data-tooltip-text", ""))
            for z in ElementTree.fromstring(d["timeline_panel"]).iter()
        }
        assert text.get(mid)
        proof = checks[rule](d, m, mid, text)
        if not proof:
            print("open", rule, q["program"], mid)
        stats[rule + (" verified" if proof else " open")] += 1
        records.append((q, proof))
    print(root.name, reader, stats)
    (out / (reader + "-marks.json")).write_text(json.dumps(stats, indent=2) + "\n")
    (out / (reader + "-marks.json.gz")).write_bytes(
        gzip.compress(json.dumps(records, ensure_ascii=False).encode(), mtime=0)
    )
