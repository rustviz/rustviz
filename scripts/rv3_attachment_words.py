"""Cross-check the words actually attached to the final marks against rustc.

Supply roots produced by render.py with INVENTORY=1. JSONL diagnostics go to
stdout, coverage to stderr. Failed renders are separately reported, never kills.
"""

import collections
import concurrent.futures
import difflib
import html
import json
import os
from pathlib import Path
import re
import sys
import xml.etree.ElementTree as ET
import zlib


def local_state(r, place):
    """Existential paths at entry to each location. Independently propagate
    the exact requested component, including whole-aggregate writes/moves.
    No checker flow bits or facts/ conclusions enter this calculation."""
    root, path = place["local"], place["projection"]
    if not all(isinstance(p, dict) and "field" in p for p in path):
        return {}
    effects = collections.defaultdict(list)
    for e in r["events"]:
        p = e.get("place")
        if not p or p["local"] != root:
            continue
        proj = p["projection"]
        if proj != path[: len(proj)]:
            continue
        k = e["k"]
        at = tuple(e["at"])
        if k in ("Assignment", "CallResult"):
            effects[at].append((1, tuple(e.get("successor") or ())))
        if k == "Move" and not e.get("copy_type") and e.get("move_out"):
            effects[at].append((2, ()))
        if k in ("ScopeEnd", "DropSite"):
            effects[at].append((4, ()))
    states = collections.defaultdict(int)
    work = [((0, 0), 1 if r["vars"][root].get("arg") else 4)]
    while work:
        point, bit = work.pop()
        if states[point] & bit:
            continue
        states[point] |= bit
        b, i = point
        bb = r["blocks"][b]
        for to in (bb["checked_targets"] if i == bb["end"][1] else [(b, i + 1)]):
            to = tuple(to)
            if r["blocks"][to[0]]["cleanup"]:
                continue
            # MIR moves the source before storing the destination.
            out = bit
            for value, target in sorted(effects.get(point, ()), reverse=True):
                if not target or to == target:
                    out = value
            work.append((to, out))
    return states


def starts(witness):
    for part in re.findall(r"from: (.*?), to:", witness):
        for kind, b, i in re.findall(
            r"(Before|OnEdge)\((?:bb\d+\[\d+\], )?bb(\d+)\[(\d+)\]", part
        ):
            yield int(b), int(i)


def inside(region, b, i):
    for lo, hi in re.findall(rf"\bbb{b}\[(\d+)(?:\.\.=(\d+))?\]", region):
        if int(lo) <= i <= int(hi or lo):
            return True
    return False


def read(arg):
    root, path = arg
    stats = collections.Counter()
    out = []
    raw = json.loads(zlib.decompress(path.read_bytes()))
    if "audit" not in raw:
        return ["failed " + str(path)], {"failed": 1}
    bodies = {
        r["body"]: r
        for r in map(
            json.loads,
            zlib.decompress(path.with_suffix(".rustc").read_bytes()).splitlines(),
        )
    }
    stats["programs"] = 1
    records = raw["audit"]["records"]
    # Reconstruct the visible row mapping without the renderer's rows.
    original = Path("rustviz-plugin/tests") / path.relative_to(root).with_suffix("")
    physical = {}
    if original.is_file():
        lines = original.read_text().splitlines()
        panel = [
            n
            for n in ET.fromstring(raw["code_panel"]).iter()
            if n.get("data-rv-kind") == "code_line"
        ]
        if len(lines) != len(panel):

            def norm(t):
                return "".join(t.split("// rustviz:")[0].split())

            visible = [
                norm(re.sub(r"^\s*\d+\s*", "", "".join(n.itertext()))) for n in panel
            ]
            match = difflib.SequenceMatcher(
                None, visible, list(map(norm, lines)), autojunk=False
            )
            for a, b, size in match.get_matching_blocks():
                for i in range(size):
                    physical[int(panel[a + i].get("data-rv-line"))] = b + i + 1
    states = {}
    seen = set()
    for node in ET.fromstring(raw["timeline_panel"]).iter():
        for spec in node.get("data-rv-proofs", "").split():
            ix, start, stop, bs, be = map(int, re.split("[:-]", spec))
            if ix in seen:
                continue
            seen.add(ix)
            x = records[ix]
            mark = node.get("data-rv-id")

            def flag(code, why):
                stats["!" + code] += 1
                out.append(
                    json.dumps(
                        dict(
                            file=str(path.relative_to(root)),
                            proof=ix,
                            mark=mark,
                            issue=code,
                            why=why,
                            text=x["explain"],
                        ),
                        ensure_ascii=False,
                    )
                )

            if x["mark"] != mark:
                flag("identity", x["mark"])
            stats["records"] += 1
            strings = []
            for attr, lo, hi, key in [
                ("text", start, stop, "explain"),
                ("brief", bs, be, "brief"),
            ]:
                value = node.get("data-tooltip-" + attr, "")
                matches = [
                    t
                    for t in (value, html.unescape(value))
                    if t.encode()[lo:hi] == x[key].encode()
                ]
                if not matches:
                    flag("range", [attr, lo, hi, value])
                else:
                    strings.append(matches[0].encode()[lo:hi].decode())
            if len(strings) != 2:
                continue
            fact = x["fact"]
            k = fact["kind"]
            r = bodies.get(x["body"])
            if not r:
                continue
            if (
                k == "Access"
                and isinstance(fact["access"], dict)
                and "Moved" in fact["access"]
            ):
                place = fact["place"]
                key = (r["body"], str(place["id"]))
                if key not in states:
                    states[key] = local_state(r, place["id"])
                at = [(pt, states[key].get(pt, 0)) for pt in starts(x["witness"])]
                if not at:
                    continue
                stats["field" if place["id"]["projection"] else "local"] += 1
                definite = (
                    " was moved out" in strings[0]
                    or " moved, no read here" in strings[1]
                )
                if definite and any(bits & 1 for _, bits in at):
                    flag("certainty", [at, strings[1]])
            if k not in ("Borrow", "End"):
                continue
            l = fact["loan"]
            if k == "End":
                edge = re.fullmatch(
                    r"Edge\(bb\d+\[\d+\], bb(\d+)\[(\d+)\]\)", x["witness"]
                )
                region = r.get(
                    "indexed" if l["index"] is not None else "inferred", {}
                ).get(str(l["region"]))
                if edge and region:
                    stats["end"] += 1
                    # Kill, StorageDead and region exit are different reasons.
                    # An explicit lifetime-continuation statement is not a claim of exit.
                    if (
                        inside(region, *map(int, edge.groups()))
                        and "lifetime continues" not in strings[0]
                    ):

                        flag("inside", [x["witness"], l["region"]])
                continue
            pt = list(map(int, re.findall(r"\d+", l["issue"])))
            borrow = next(
                (
                    e
                    for e in r["events"]
                    if e["k"] in ("Borrow", "Reservation") and e["at"] == pt
                ),
                None,
            )
            if not borrow:
                continue
            if "Call" in (fact.get("to") or {}):
                # For an argument passed via another reference, the
                # mutability word describes the reborrow, not the root.
                final = borrow
                arg = (
                    (fact.get("usage") or {}).get("Argument")
                    if isinstance(fact.get("usage"), dict)
                    else None
                )
                if arg and arg.get("via") and arg.get("passed"):
                    legs = [
                        e
                        for e in r["events"]
                        if e["k"] == "Borrow"
                        and e["place"] == arg["via"]
                        and e["store"] == arg["passed"]
                        and e["region"] == arg["region"]
                    ]
                    if len(legs) == 1:
                        final = legs[0]
                for t in strings:
                    m = re.search(
                        r"\b(immutable|mutable) (?:re)?borrow\b|\b(?:re)?borrows? .*?\b(immutably|mutably)\b",
                        t,
                        re.I,
                    )
                    if m:
                        stats["kind"] += 1
                        if (m[1] or m[2]).lower().startswith("imm") != (
                            final["kind"] == "Shared"
                        ):
                            flag("kind", [final["kind"], t])
                            break
                src = borrow["place"]
                names = [
                    n["name"]
                    for n in r["vars"][src["local"]].get("names", [])
                    if n["place"] == src
                ]
                if len(names) == 1 and node.get("data-rv-kind") == "call":
                    stats["name"] += 1
                    display = l["source"]["name"]
                    if not re.fullmatch(
                        re.escape(names[0]) + r"[₀-₉]*", display
                    ) or not all(
                        re.search(r"(?<!\w)" + re.escape(display) + r"(?!\w)", t)
                        for t in strings
                    ):

                        flag("name", [names, l["source"]["name"], strings])
                    col = node.get("data-rv-var", "").split("@")[0]
                    if col not in (display, names[0]):
                        flag("column", [col, display])
                    site = r["sites"][l["issue"]]
                    row = int(node.get("data-rv-line", 0))
                    row = physical.get(row, row)
                    # For multidimensional indexing the call can begin on
                    # the next row. Demand the actual Index::index MIR site.
                    callee = fact["to"]["Call"]
                    loc = callee["at"]
                    call = r["sites"].get(loc)
                    index = call and any(
                        e["k"] == "CallResult"
                        and e.get("callee", "")
                        and e["callee"].endswith("::index")
                        and ("bb%d[%d]" % tuple(e["at"])) == loc
                        for e in r["events"]
                    )
                    if site["line"] != row and not (index and call["line"] == row):
                        flag("row", [row, site["line"]])
                # Arrows and call glyphs denote one operation. An owner
                # dot can collect additional steps in a closure body.
                if node.get("data-rv-kind") in ("arrow", "call") and node.get(
                    "data-rv-effect"
                ):
                    stats["issuer"] += 1
                    if not any(
                        q.split("@")[-1].split("/")[0] == l["issue"]
                        for q in node.get("data-rv-effect").split()
                    ):
                        flag("issuer", [l["issue"], node.get("data-rv-effect")])
    return out, stats


if __name__ == "__main__":
    counts = collections.Counter()
    with concurrent.futures.ProcessPoolExecutor(int(os.environ.get("JOBS", 5))) as pool:
        for errors, stats in pool.map(
            read,
            (
                (Path(d), p)
                for d in sys.argv[1:]
                for p in sorted(Path(d).rglob("*.rs.z"))
            ),
            chunksize=5,
        ):
            counts.update(stats)
            for line in errors:
                print(line)
    print(counts, file=sys.stderr)
    sys.exit(int(any(k.startswith("!") or k == "failed" for k in counts)))
