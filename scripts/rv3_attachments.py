"""Independent post-render checks. Read final SVG, compiler MIR export and a separate
rustc HIR walk. Each issue is one attached proof in both styles, never a
second count for a polygon drawn over the same stroke. Keep actual probe
diagnostics (including name errors), distinct from a missing insertion site.

Run: python3 scripts/rv3_attachments.py CACHE [CACHE ...] --work DIR
 --combos DIR --generated DIR --examples DIR --output results.jsonl
CACHE contains *.rs.z and *.rs.rustc files produced with RV3_RUSTC_EVENTS.
Use the same pinned compiler for building the HIR helper and compiling edits.
"""

import difflib, multiprocessing, argparse, collections, functools, hashlib, html, json, os, re, subprocess, sys, zlib
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree import ElementTree as ET
from rv3_borrow_intervals import inspect as inspect_intervals
from rv3_component_moves import array_match, slot_reading
from rv3_attachment_identity import inspect as verify_elements
import rv3_loop_exits as loop_exits
from rv3_outcome_claims import edited_read, inspect_chain_exits, inspect_returns


def expression_join(body, record, root, line, rows, raw, resolved, nodes, records):
    """Test the actual merge before a shadow is installed or a break
    leaves the block. Require both MIR predecessors to end on the same
    HIR if-expression and a primary E0382 on the inserted old read.
    """
    from rv3_attachment_words import local_state

    fact = record["fact"]
    place = fact["place"]["id"]
    old, stop = root["source"]["callsite"]
    symbol = root["name"]
    name = fact["place"]["name"]
    if (place["projection"] or root["place"] != place or fact["moved"] != fact["place"]
            or not body["vars"][place["local"]]["arg"] or name not in (symbol, "r#" + symbol)
            or raw[old:stop] != name.encode() or root["source"]["span"] != [old, stop]
            or root["source"]["lowering"] or root["source"]["macros"]
            or record["body"] != body["body"] or record["mark"] != nodes[record["id"]].get("data-rv-id")):
        return False
    point = re.fullmatch(r"Point\(Before\(bb(\d+)\[0\]\)\)", record["witness"])
    if not point:
        return False
    if (record["explain"] != f"At the join, {name} may have been moved out. "
            "Only some incoming paths leave it initialized, so you can’t read it."
            or record["brief"] != f"At the join, {name} isn’t initialized on every path because of a possible move."):
        return False
    # The denial must be on the original parameter column. A shadow
    # carrying the same source name cannot use that column's evidence.
    def on_column(x):
        return (nodes[x["id"]].get("data-hash") == nodes[record["id"]].get("data-hash")
                and x["body"] == body["body"])
    headings = [x["fact"]["label"]["Column"]["place"]["id"] for x in records
                if x["fact"]["kind"] == "Caption" and "Column" in x["fact"]["label"]
                and x["id"] in nodes and on_column(x)]
    if headings != [place] or not nodes[record["id"]].get("data-hash"):
        return False
    defs = {(lo, hi) for lo, hi, _, _, owner, _, ident in rows["definition"]
            if owner == str(body["body"]) and symbol == ident}
    if (old, stop) not in defs:
        return False
    target = int(point[1]), 0
    inputs = [tuple(block["end"]) for block in body["blocks"]
              if block["real"] and not block["cleanup"] and list(target) in block["targets"]]
    if len(inputs) != 2:
        return False
    earlier = local_state(body, place, checked=False)
    if (earlier.get(target) != 3 or {earlier.get(i) for i in inputs} != {1, 2}
            or any(tuple(e["at"]) in inputs and e.get("place") == place for e in body["events"])):
        return False
    expected = [[f"bb{b}[{j}] -> bb{target[0]}[0]", earlier[b, j] == 1] for b, j in inputs]
    if sorted(fact["incoming"]) != sorted(expected):
        return False
    sites = [body["sites"][f"bb{b}[{j}]"] for b, j in inputs]
    if any(s["macros"] or s["lowering"] or s["span"] != s["callsite"] for s in sites):
        return False
    matches = [(lo, hi) for lo, hi, _, last, *_ in rows["if"]
               if last == line and all([lo, hi] == s["span"] for s in sites)]
    if len(matches) != 1:
        return False
    start_if, end_if = matches[0]
    departures = [(lo, hi) for lo, hi, *_ in rows["break"] if lo < start_if < end_if <= hi]
    if departures:
        # A probe after this statement can fall on the path that did
        # not break. Keep the result of the inner expression in a
        # temporary and read at the join before supplying the break.
        return len(departures) == 1 and resolved(start_if, end_if, name, old) == "E0382"
    physical = sum(map(len, raw.splitlines(keepends=True)[:line]))
    bindings = []
    for lo, hi, _, last, owner, _, _, stmt_end, _, stmt_last, start, finish, *_ in rows["initializer"]:
        span = int(start), int(finish)
        if (owner != str(body["body"]) or last != line or int(stmt_last) != line
                or (lo, hi) != (start_if, end_if) or raw[slice(*span)] != name.encode()
                or not old < span[0] < lo or span not in defs
                or not hi <= int(stmt_end) <= physical):
            continue
        for idx, var in enumerate(body["vars"]):
            dest = dict(local=idx, projection=[])
            if any(n["place"] == dest and n["name"] == symbol and tuple(n["source"]["callsite"]) == span
                   for n in var.get("names", ())):
                bindings.append((lo, hi, span[0], dest))
    if len(bindings) != 1:
        return False
    lo, hi, new, dest = bindings[0]
    later = local_state(body, dest, checked=False)
    if (dest == place or later.get(target) != 1 or any(later.get(i) != 1 for i in inputs)
            or any(tuple(e["at"]) in inputs and e.get("place") == dest for e in body["events"])):
        return False
    # The hidden value of the initializer is retained, preserving
    # its type. E0382 must be primary exactly on the inserted read.
    return (resolved(physical, physical, name, old) == "other binding"
            and resolved(physical, physical, name, new) == "ok"
            and resolved(lo, hi, name, old) == "E0382")


def guard_gap(rows, raw, line, physical):
    """A match arm list is not a block of statements. Check a read
    at the entry of its first guard, before the first expression.
    Require the HIR match, whole arm, pattern and guard block."""
    choices = set()
    for arm in rows["leg"]:
        if len(arm) != 16 or arm[-1] != "match" or arm[6] != "0":
            continue
        a, z, lo, hi, pat, stop, first, _ = map(int, arm[7:15])
        if (lo != line or hi <= lo or first != line + 1 or not a < physical <= pat < stop
                or not any(x[:4] == [a, z, lo, hi] for x in rows["match"])):
            continue
        for g in rows["guard"]:
            if (g[4:7] == arm[4:7] and g[7:11] == arm[11:15]
                    and stop <= g[0] < g[1] <= arm[0] and g[2] == first
                    and any(x[:4] == g[:4] for x in rows["block"])
                    and raw[g[0]:g[0]+1] == b"{"):
                choices.add(g[0]+1)
    if len(choices) == 1:
        return choices.pop()


def compiler(source, edition="2024"):
    return [
        "rustc",
        "--edition",
        edition,
        "--crate-name",
        "rv",
        "--crate-type",
        "lib",
        "-Awarnings",
        "--emit=metadata",
        "--error-format=json",
        "-o",
        str(args.work / (str(os.getpid()) + ".rmeta")),
        "-",
    ]


def loc(pair):
    return "bb%d[%d]" % tuple(pair)


def controls(body, checked=False):
    """Normal CFG with no unwind, FalseUnwind or imaginary match targets."""
    blocks = {
        b["end"][0]: b
        for b in body["blocks"]
        if not b["cleanup"] and (b["checked"] if checked else b["real"])
    }
    graph = {
        i: [j for j, _ in b["checked_targets" if checked else "targets"] if j in blocks]
        for i, b in blocks.items()
    }

    @functools.lru_cache(None)
    def reach(start, omit=-1):
        seen, todo = set(), [start]
        while todo:
            n = todo.pop()
            if n == omit or n in seen or n not in graph:
                continue
            seen.add(n)
            todo.extend(graph[n])
        return seen

    return graph, reach


def direct_holder(body, record, holder, target, index, line, end, rows, raw, resolved, nodes, records):
    """Prove the displayed holder is the loan's actual destination and
    that a read still resolves to that particular binding in each gap.
    A repeated shadow caption has a disambiguating declaration line.
    """
    if (not holder or holder["id"]["projection"] or holder["ty"] != "SharedRef"
            or record["body"] != body["body"] or record["fact"].get("holder") != holder
            or line >= end or record["id"] not in nodes
            or record["mark"] != nodes[record["id"]].get("data-rv-id")):
        return
    loans = [v for v in body["loans"] if v["place"] == target and v["store"] == holder["id"]
             and v["kind"] == "Shared" and (index is None or v["loan"] == index)]
    if len(loans) != 1:
        return
    loan = loans[0]
    issues = [e for e in body["events"] if e["k"] == "Borrow" and e.get("loan") == loan["loan"]]
    if len(issues) != 1 or any(issues[0].get(k) != loan[k] for k in ("at", "place", "kind", "store")):
        return
    var = body["vars"][holder["id"]["local"]]
    names = [v for v in var.get("names", ()) if v["place"] == holder["id"]]
    if not var.get("immutable_ref") or len(names) != 1:
        return
    name, src = names[0]["name"], names[0]["source"]
    lo, hi = src["callsite"]
    declared = src["line"]
    if (src["span"] != [lo, hi] or src["lowering"] or src["macros"]
            or raw[lo:hi] != name.encode() or declared > line
            or not any((a, b, l, h, owner, ident) == (lo, hi, declared, declared, str(body["body"]), name)
                       for a, b, l, h, owner, _, ident in rows["definition"])):
        return
    # Each reference can have a column heading AND an extent
    # bracket. Account for all displays of the binding. Only a real
    # heading can establish the shadow name. A bracket with a source
    # has to name the lender of this same loan.
    heads, extents = [], []
    for v in records:
        if v["body"] != body["body"] or v["id"] not in nodes or v["fact"]["kind"] != "Caption":
            continue
        column = v["fact"]["label"].get("Column") if isinstance(v["fact"]["label"], dict) else None
        if not column or column["place"] != holder:
            continue
        painted = nodes[v["id"]]
        if painted.get("data-rv-id") != v["mark"] or column["arg"] or column["mutable"]:
            return
        if column["bracket"]:
            if (painted.get("data-rv-kind") != "bracket" or column["shadow"]
                    or column["source"] and column["source"]["id"] != target):
                return
            extents.append(column)
        elif painted.get("data-rv-kind") == "header":
            heads.append((v, column))
        else:
            return
    if len(heads) != 1:
        return
    head, column = heads[0]
    if any(part["hash"] != column["hash"] for part in extents):
        return
    if holder["name"] == name:
        if column["shadow"] or head["mark"] != "hdr:" + name:
            return
    else:
        # A new first shadow of an argument in each sibling block.
        # Check the incoming binding too, before the new let statement.
        shadow = column["shadow"]
        if (not shadow or shadow[1:] != [name, declared] or shadow[0]["name"] != name
                or shadow[0]["id"]["projection"] or not body["vars"][shadow[0]["id"]["local"]]["arg"]
                or (column.get("declaration") or {}).get("line") != declared
                or head["mark"] != f"hdr:{name}₂" or holder["name"] != f"{name}₂(L{declared})"):
            return
        title = f"{holder['name']} shadows {name}. It’s a new immutable variable named {name}."
        if head["brief"] != title or head["explain"] != title:
            return
        before = [a for a, b, l, h, *_ in rows["stmt"] if l == declared == h and a < lo < hi <= b]
        prior = [v["source"]["callsite"][0] for v in body["vars"][shadow[0]["id"]["local"]]["names"]
                 if v["name"] == name and v["place"] == shadow[0]["id"]]
        if (len(before) != 1 or len(prior) != 1 or resolved(before[0], before[0], name, prior[0]) != "ok"
                or any(f"through {holder['name']}." not in record[k] for k in ("brief", "explain"))):
            return
    lines = raw.splitlines(keepends=True)
    for row in range(line, end):
        at = sum(map(len, lines[:row]))
        if not any(h == row and b <= at for a, b, l, h, *_ in rows["stmt"]):
            return
        if resolved(at, at, name, lo) != "ok":
            return
    return name


def assignment_field(body, root, ident, loan, issued, explain, brief, holder=None):
    """Return the exact place to probe for the 'assign to' restriction.

    Use the compiler's issued loan and typed fields. An elided index is
    usable for a source edit only with a single dominating constant store.
    """
    if "assign to " not in explain or "assign to " not in brief:
        return
    origin = root["id"]
    dst = issued["place"]
    prefix = origin["projection"]
    owner = root["name"]
    if (
        origin["local"] != dst["local"]
        or dst["projection"][:len(prefix)] != prefix
        or any(not isinstance(c, dict) or set(c) != {"field"} for c in prefix)
        or prefix and not body["vars"][dst["local"]]["copy_type"]
        or issued["kind"] != "Shared"
        or loan["mutable"] or loan["through"]
        or loan["loan"] != issued["loan"]
        or loan["target"]["id"] != dst
    ):
        return
    borrows = [e for e in body["events"] if e["k"] == "Borrow" and e.get("loan") == issued["loan"]]
    if len(borrows) != 1:
        return
    event = borrows[0]
    if any(event.get(k) != issued[k] for k in ("at", "place", "kind", "store")):
        return
    if not event.get("fields"):
        return
    fields = iter(event["fields"])
    written = display = ident
    for step, component in enumerate(dst["projection"]):
        if step == len(prefix) and display != owner:
            return
        if not isinstance(component, dict):
            return
        if set(component) == {"field"}:
            field = next(fields, None)
            if not field or not re.fullmatch(r"(?:r#)?\w+", field):
                return
            display += "." + field
            written += "." + field
        elif set(component) == {"index"}:
            idx = component["index"]
            defs = [e for e in body["events"] if e["k"] == "Assignment"
                    and e["place"] == {"local": idx, "projection": []}]
            if len(defs) != 1 or body["vars"][idx].get("arg") or body["vars"][idx].get("names"):
                return
            val = defs[0]
            n = val.get("usize")
            if type(n) is not int or n < 0 or not val.get("constant") or val.get("type") != "usize":
                return
            start, w = val["at"]
            end, r = issued["at"]
            _, reach = controls(body)
            if end not in reach(0) or end in reach(0, start) or (start == end and w >= r):
                return
            written += f"[{n}]"
            display += "[…]"
        else:
            return
    if (next(fields, None) is not None or loan["target"]["name"] != display
            or len(prefix) >= len(dst["projection"]) or not display.startswith((owner + ".", owner + "[…]"))):
        return
    action = "replace" if body["vars"][dst["local"]]["copy_type"] else "move"
    tail = f"assign to {display} or borrow {display} mutably."
    via = f" through {holder}" if holder else ""
    if (explain, brief) == (
        f"While {display} is borrowed immutably{via}, you can’t {action} {owner} as a whole, {tail}",
        f"During {display}’s immutable borrow, you can’t {action} all of {owner}, {tail}",
    ):
        return written, action


def program(item):
    path, name = item
    source = args.tests / name
    if name.startswith("combos/"):
        source = args.combos / path.name[:-2]
    if name.startswith("generated/"):
        source = args.generated / path.name[:-2]
        if not source.exists():
            source = args.examples / path.name[:-2]
    raw = source.read_bytes()
    d = json.loads(zlib.decompress(path.read_bytes()))
    bodies = {
        r["body"]: r
        for r in map(
            json.loads,
            zlib.decompress(path.with_suffix(".rustc").read_bytes()).splitlines(),
        )
    }
    rows = collections.defaultdict(list)
    hir = args.work / "hirlog" / name
    hir_version = driver_version
    if (
        not hir.exists()
        or not (hir.parent / (hir.name + ".sha")).exists()
        or (hir.parent / (hir.name + ".sha")).read_text()
        != hashlib.sha256(raw + hir_version).hexdigest()
    ):
        hir.parent.mkdir(parents=True, exist_ok=True)
        p = subprocess.run(
            [args.work / "hir", "--sysroot", sysroot, *compiler(source)[1:-1], source],
            capture_output=True,
            check=True,
        )
        hir.write_bytes(p.stdout)
        (hir.parent / (hir.name + ".sha")).write_text(
            hashlib.sha256(raw + hir_version).hexdigest()
        )
    for entry in hir.read_text().splitlines():
        k, *v = entry.split()
        rows[k].append([*map(int, v[:4]), *v[4:]])
    svg = ET.fromstring(d["timeline_panel"])
    nodes = {
        int(i): n
        for n in svg.iter()
        for i in re.findall(r"(\d+):\d+-\d+:", n.get("data-rv-proofs", ""))
    }
    records = d["audit"]["records"]
    groups = collections.defaultdict(list)
    for x in records:
        if x["id"] in nodes:
            groups[x["node"]].append(x)
    out = []
    stats = collections.Counter()
    controls_by_id = {}
    array_exits = {}
    # Hidden source and repeated diagram rows are resolved from the
    # serialized source panel. Never use a timeline's model row as a
    # source offset when a hidden line intervenes.
    real_line = {}
    panel = [
        n
        for n in ET.fromstring(d["code_panel"]).iter()
        if n.get("data-rv-kind") == "code_line"
    ]
    source_lines = raw.decode().splitlines()
    if len(panel) != len(source_lines):
        normalize = lambda t: "".join(t.split("// rustviz:")[0].split())
        shown = [
            normalize(re.sub(r"^\s*\d+\s*", "", "".join(n.itertext()))) for n in panel
        ]
        original = [normalize(t) for t in source_lines]
        for i, j, count in difflib.SequenceMatcher(
            None, shown, original, autojunk=False
        ).get_matching_blocks():
            for offset in range(count):
                real_line[int(panel[i + offset].get("data-rv-line"))] = j + offset + 1

    verify_elements(name, svg, records, real_line, out, stats)
    inspect_chain_exits(name, svg, rows, bodies, real_line, raw, out, stats)
    resolved = edited_read(args.work, sysroot, compiler(source), driver_version, raw)
    inspect_returns(name, svg, rows, bodies, real_line, raw, resolved, out, stats)

    @functools.lru_cache(None)
    def probe(op, place, line, *, literal_index=False):
        """A real statement boundary or a wrapped tail expression with unchanged value."""
        spelling = r"(?:r#)?\w+(?:\.\w+)*"
        if literal_index:
            spelling = r"(?:r#)?\w+(?:\.(?:r#)?\w+|\[[0-9]+\])*"
        if not re.fullmatch(spelling, place):
            return "no-gap"
        expr = {
            "read": "let _ = &(" + place + ");",
            "mut": "let _ = &mut (" + place + ");",
            "move": "let _rv_moved = " + place + ";",
            "assign": place + " = { fn fresh<T>() -> T { loop {} } fresh() };",
        }[op]
        inserts = [
            (hi, hi)
            for lo, hi, l, h, *_ in rows["stmt"]
            if h == line and raw[hi - 1 : hi] in (b";", b"}")
        ]
        inserts += [
            (lo + 1, lo + 1)
            for lo, hi, l, h, *_ in rows["block"]
            if l == line < h and raw[lo : lo + 1] == b"{"
        ]
        inserts += [
            (lo, hi)
            for key in ("tail", "arm")
            for lo, hi, l, h, *_ in rows[key]
            if l == line
        ]
        # Prefer the gap after the physical row. A nested assignment
        # inside an if can make an earlier edit spuriously succeed.
        physical = sum(map(len, raw.splitlines(keepends=True)[:line]))
        candidates = (
            [(physical, physical)]
            if any(a <= line < b for _, _, a, b in rows["block"])
            else []
        )
        if op == "read" and candidates and rows["guard"]:
            guard = guard_gap(rows, raw, line, physical)
            if guard is not None:
                candidates.insert(0, (guard, guard))
                stats["first guard probes"] += 1
        for lo, hi in candidates + sorted(set(inserts), key=lambda pair: -pair[0]):
            code = ("\n" + expr + "\n").encode()
            if hi > lo:
                # Evaluate an arm or tail before testing. Inserting a
                # probe before a moved operand tests a different gap.
                code = (
                    b"match ("
                    + raw[lo:hi]
                    + b") { _rv_arm_value => {"
                    + code
                    + b"_rv_arm_value} }"
                )
            edit = raw[:lo] + code + raw[hi:]
            digest = hashlib.sha256(b"1" + edit).hexdigest()
            result = args.work / "probes" / digest
            if not result.exists():
                p = subprocess.run(compiler(source), input=edit, capture_output=True)
                diagnostics = [
                    json.loads(z) for z in p.stderr.splitlines() if z.startswith(b"{")
                ]
                codes = [
                    (z.get("code") or {}).get("code", "syntax")
                    for z in diagnostics
                    if z.get("level") == "error" and z.get("spans")
                ]
                answer = (
                    "ok"
                    if p.returncode == 0
                    else ",".join(sorted(set(codes))) or "syntax"
                )
                tmp = result.with_suffix("." + str(os.getpid()))
                tmp.write_text(answer)
                tmp.replace(result)
            answer = result.read_text()
            if answer == "ok" and any(
                l <= line <= h for k in ("return", "break", "continue") for _, _, l, h in rows[k]
            ):
                # rustc does not run borrow checking on dead statements.
                # Confirm dead probe code with its own unreachable lint.
                q = subprocess.run(
                    [*compiler(source)[:-1], "-Dunreachable-code", "-"],
                    input=edit,
                    capture_output=True,
                )
                start = lo + code.index(expr.encode())
                if any(
                    sp["is_primary"] and sp["byte_start"] <= start < sp["byte_end"]
                    for diag in q.stderr.splitlines() if diag.startswith(b"{")
                    for j in [json.loads(diag)]
                    if (j.get("code") or {}).get("code") == "unreachable_code"
                    for sp in j["spans"]
                ):
                    stats["dead probe"] += 1
                    # Also check a reachable fallthrough at an enclosing
                    # statement. Never transfer a successful dead use to
                    # a sibling lane, or hide a live one behind a lint
                    # raised by independent code elsewhere in the body.
                    return "unreachable"
            if "E0425" in answer or "syntax" not in answer and "E0308" not in answer:
                stats["edits"] += 1
                stats[op] += 1
                return answer
        stats["no legal edit"] += 1
        return "no-gap"

    for id_, n in nodes.items():
        x = records[id_]
        mark = n.get("data-rv-id", "")
        if x["mark"] != mark:
            raise ValueError((name, mark, x["mark"]))
        fact = x["fact"]
        kind = fact["kind"]
        if kind not in ("Access", "StorageEnd", "Caption", "Join") and not x.get(
            "label"
        ):
            continue
        if kind == "Caption" and "Column" not in fact["label"]:
            continue
        r = bodies.get(x["body"])
        if r is None:
            continue
        text = x["explain"]
        for style, key in [("text", "explain"), ("brief", "brief")]:
            visible = n.get("data-tooltip-" + style, "")
            if x[key] not in html.unescape(visible) and x[key] not in visible:
                raise ValueError((name, mark, x[key], visible))
        stats["statements"] += 1
        line = int(n.get("data-rv-line", 0))
        end = int(n.get("data-rv-line-end", line))

        line = real_line.get(line, line)
        end = real_line.get(end, end)

        def flag(code, reason):
            stats[code] += 1
            out.append(
                dict(
                    file=name,
                    body=x["body"],
                    mark=mark,
                    proof=id_,
                    issue=code,
                    reason=reason,
                    text=text,
                    brief=x["brief"],
                )
            )

        def graph():
            if r["body"] not in controls_by_id:
                controls_by_id[r["body"]] = controls(r)
            return controls_by_id[r["body"]]

        # A while-let is not a match with an arm for the failing
        # variant. Correlate the HIR pattern span with the switch, then
        # walk *both* real legs to distinguish exhaustion from repetition.
        if x.get("arm") and rows["while_pattern"]:
            test, to = x["arm"].split(" -> ")
            if any([a, b] == r["sites"][test]["callsite"]
                   for a, b, *_ in rows["while_pattern"]):
                block, target = (int(q.split("[")[0][2:]) for q in (test, to))
                g, reach = graph()
                bb = r["blocks"][block]
                if (target in g.get(block, []) and block not in reach(target)
                        and any(block in reach(z) for z in g[block] if z != target)):
                    variants = [
                        v["name"]
                        for op in r["events"]
                        if op.get("op") == "Discriminant" and op.get("place") == bb.get("tested")
                        and op["at"][0] == block
                        for v in op.get("variants") or []
                        if dict(bb.get("switch", [])).get(v["tag"], bb["otherwise"]) == target
                    ]
                    stats["while exits"] += 1
                    for t in (text, x["brief"]):
                        if re.search(r"\b[Ii]n the \w+ arm,", t):
                            flag("while", [test, to, variants, t])
                        elif "After the loop ends on " in t and not any(
                                "ends on " + v + "," in t for v in variants):
                            flag("while-variant", [test, to, variants, t])

        # Carriers can be distinct from a restriction's principal name.
        # Confirm the live loan belongs to the lender in the original
        # compiler body and test the holder name at every visible gap.
        holders = list(x.get("carriers", []))
        if (
            fact.get("access") in ("SharedLoan", "ExclusiveLoan")
            and fact.get("holder")
            and not fact["holder"]["id"]["projection"]
        ):
            holders.append((fact["holder"], None))
        for h, idx in holders:
            if not any(
                h["name"] in t and ("through " in t or "while " in t)
                for t in (text, x["brief"])
            ):
                continue
            if idx is not None:
                loan = next((v for v in r["loans"] if v["loan"] == idx), None)
                if not loan or loan["place"] != fact["place"]["id"]:
                    flag("holder", [idx, h, "wrong lender"])
                    continue
            names = r["vars"][h["id"]["local"]].get("names", [])
            originals = {v["name"] for v in names if v["place"] == h["id"]}
            for original in originals:
                if not re.fullmatch(re.escape(original) + r"[₀-₉]*", h["name"]):
                    verified = direct_holder(r, x, h, fact["place"]["id"], idx,
                                             line, end, rows, raw, resolved, nodes, records)
                    if verified != original:
                        continue
                    stats["resolved shadow holders"] += 1
                for row in range(line, end):
                    outcome = probe("read", original, row)
                    stats["holder checks"] += 1
                    if "E0425" in outcome or "E0382" in outcome:
                        flag("holder", [idx, original, row, outcome])
                break
            else:
                flag("holder", [idx, h, "no corresponding rustc binding"])
        import rv3_bypasses
        if rv3_bypasses.claimed([text, x["brief"]]) or x.get("bypass_assignment") is not None:
            if not rv3_bypasses.locate(r, rows, raw, n, x, nodes, records, line, end, resolved):
                flag("F3", ["unproven assignment or join", x.get("bypass_assignment")])
            else:
                stats["resolved assignment jumps"] += 1
        elif loop_exits.claimed([text, x["brief"]]):
            proof = loop_exits.locate(r, rows, raw, n, fact, nodes, records, line, end)
            if not proof or not loop_exits.substantiated(proof, fact["place"]["name"], resolved):
                flag("F3", ["unproven state after loop", proof])
            else:
                stats["loop postconditions"] += 1
        elif "After the loop," in text or "After the loop," in x["brief"]:
            cue = (x.get("cue") or {}).get("LoopExit")
            if cue:
                # Locate the repeated leg, then a break targeting *that*
                # loop. A return from within it never suffices.
                repeat = cue["repeat"]
                test = r["sites"][repeat]["callsite"]
                target = min(
                    (
                        (b - a, a, b)
                        for a, b, l, h in rows["loop"]
                        if a <= test[0] <= test[1] <= b
                    ),
                    default=None,
                )
                if target is not None:
                    _, lo, hi = target
                    exits = [
                        (a, b)
                        for a, b, _, _, u, v, *_ in rows["exits"]
                        if (int(u), int(v)) == (lo, hi)
                    ]
                    g, reach = graph()
                    loop_end = int(re.search(r"bb(\d+)", cue["operation"])[1])
                    if exits and not any(
                        loop_end in reach(int(site.split("[")[0][2:]))
                        and any(
                            a <= pos["callsite"][0] <= pos["callsite"][1] <= b
                            for a, b in exits
                        )
                        for site, pos in r["sites"].items()
                    ):
                        flag("F3", ["break cannot reach endpoint", repeat, loop_end])
                        continue
                    if not exits:
                        flag("F3", ["no break for this loop", repeat])
                        continue
                    stats["break checks"] += 1
            for _, _, l, h in rows["loop"]:
                if l <= line < h and any(
                    l <= u <= line <= v <= h for _, _, u, v in rows["return"]
                ):
                    flag("F3", "return inside loop on lines %s–%s" % (l, h))
                    break
        if kind == "StorageEnd" and fact.get("initialized") is not None:
            others = [
                y
                for y in groups[x["node"]]
                if y["fact"]["kind"] == kind
                and y["fact"]["place"] == fact["place"]
                and y["fact"].get("initialized") == (not fact["initialized"])
            ]
            if others:
                # Product of the normal CFG and one bit, "was this slot
                # assigned since the last StorageDead?". Compare *all*
                # visits to the displayed endpoint, not its chosen route.
                v = fact["place"]["id"]["local"]
                exit_at = re.search(r"bb(\d+)\[(\d+)\]", x["witness"])
                endpoint = tuple(map(int, exit_at.groups()))
                g, _ = graph()
                effects = collections.defaultdict(list)
                for e in r["events"]:
                    if e.get("place") != {"local": v, "projection": []}:
                        continue
                    if e["k"] in ("Assignment", "CallResult", "ScopeEnd"):
                        block, idx = e["at"]
                        effects[block].append((idx, e["k"] != "ScopeEnd"))
                work = [(0, r["vars"][v]["arg"])]
                seen = set()
                end_states = set()
                while work:
                    b, assigned = work.pop()
                    if (b, assigned) in seen:
                        continue
                    seen.add((b, assigned))
                    for i, value in sorted(effects[b]):
                        if (b, i) == endpoint:
                            end_states.add(assigned)
                        assigned = value
                    work.extend((t, assigned) for t in g.get(b, []))
                if end_states != {fact["initialized"]}:
                    flag("F2", ["different binding history", sorted(end_states)])
                    continue
                stats["history checks"] += 1
            if others and (
                not x["label"] or any(y["label"] == x["label"] for y in others)
            ):
                flag("F2", [x["witness"], [(y["witness"], y["label"]) for y in others]])
        if kind not in ("Caption", "Access", "Join"):
            continue
        p = fact["label"]["Column"]["place"] if kind == "Caption" else fact["place"]
        if not p or not p.get("id"):
            continue
        local = p["id"]["local"]
        if local >= len(r["vars"]):
            continue
        var = r["vars"][local]
        root = next(
            (z for z in var.get("names", []) if not z["place"]["projection"]), None
        )
        if not root:
            continue
        start, stop = root["source"]["callsite"]
        ident = root["name"]
        binding = next(
            (v for v in rows["binding"] if v[4] == ident and start <= v[0] < stop), None
        )
        place = p["name"]
        if kind == "Caption":
            if (
                binding
                and binding[5] == "mutref"
                and place == ident
                and re.search(r", immutable\b", text)
            ):
                flag("M4", binding[:6])
            continue
        if kind == "Join":
            # A normal fallthrough gap can exclude the early break that
            # reaches the distant merge. Probe the actual gap, not the join.
            if fact.get("moved"):
                val = probe("read", place, line)
                # A claim expressly limited to the incoming state before a
                # store makes no denial after it. Independently require the
                # actual covering write on the sole normal continuation.
                before = False
                if "to this assignment" in text and "before assignment" in x["brief"]:
                    g, _ = graph()
                    cursor = int(re.search(r"bb(\d+)", x["witness"])[1])
                    visited = set()
                    while cursor not in visited:
                        visited.add(cursor)
                        writes = [
                            ev
                            for ev in r["events"]
                            if ev["at"][0] == cursor
                            and ev["k"] == "Assignment"
                            and ev["place"]["local"] == local
                        ]
                        if writes:
                            ev = min(writes, key=lambda z: z["at"])
                            dest = ev["place"]["projection"]
                            before = dest == p["id"]["projection"][: len(dest)]
                            break
                        if len(g.get(cursor, [])) != 1:
                            break
                        cursor = g[cursor][0]
                    if not before:
                        flag("F1", ["no matching store", x["witness"]])
                if val == "ok" and not before and expression_join(
                    r, x, root, line, rows, raw, resolved, nodes, records
                ):
                    stats["verified expression join reads"] += 1
                elif (val == "ok" and not before) or "E0425" in val:
                    flag("F1", [val, x["witness"]])
            continue
        a = fact["access"]
        tag = a if isinstance(a, str) else next(iter(a))
        if tag in (
            "Initialized",
            "Read",
            "Readable",
            "HoldsRef",
            "Owns",
            "Available",
        ) or re.search(r"\b(?:owns|holds) (?:a|an|its|the) ", text):
            for l0, h0, l, h, lo, hi, *_ in rows["let"]:
                if (
                    l <= line < h
                    and int(lo) <= start < int(hi)
                    and not root["source"]["macros"]
                ):
                    flag("K1", [ident, l, h, probe("read", ident, line)])
                    break
        # A field may have its own column before the root let is
        # complete. Check the entire interval even when the text only
        # describes the type. The same check detects strokes misdated
        # before the enclosing function begins.
        if binding and tag not in ("BeforeBinding", "UntilDead"):
            declaration = next(
                (
                    (left, right, l, h)
                    for left, right, l, h, lo, hi, *_ in rows["let"]
                    if int(lo) <= start < int(hi)
                ),
                None,
            )
            if declaration:
                left, right, l, h = declaration
                stop_rows = [
                    z for u, v, _, z in rows["block"] if u < left and right < v
                ]
                for row in range(line, max(line + 1, end)):
                    if h <= row and stop_rows and row < min(stop_rows):
                        stats["scope in block"] += 1
                        continue
                    answer = probe("read", ident, row)
                    stats["scope outside"] += 1
                    if "E0425" in answer or row < h and not root["source"]["macros"]:
                        if not any(y["proof"] == id_ and y["issue"] == "K1" for y in out):
                            flag("scope", [ident, row, l, h, tag, answer])
                        break
            elif binding[2] > line:
                answer = probe("read", ident, line)
                if "E0425" in answer:
                    flag("scope", [ident, line, binding[2], tag, answer])
        if (
            tag == "ExclusiveLoan"
            and any(l <= line < h for _, _, l, h in rows["closure"])
            and "direct" in text
        ):
            answer = probe("read", place, line)
            if answer == "ok":
                flag("M2", answer)
            if "E0425" in answer:
                flag("K1", [ident, line, end, answer])
        inspect_intervals(rows, r, raw, x, line, end, stats, flag)
        if x.get("next_move"):
            move = x["next_move"]
            place_id = p["id"]
            at = move[-1]
            if not isinstance(at, str):
                at = None
            if at in r["sites"]:
                g, reach = graph()
                pred = int(re.search(r"bb(\d+)", x["witness"])[1])
                if (
                    int(at.split("[")[0][2:]) not in reach(pred)
                    or r["sites"][at]["line"] != move[0]
                    or not any(
                        e["k"] == "Move"
                        and loc(e["at"]) == at
                        and e.get("place") == place_id
                        for e in r["events"]
                    )
                ):
                    flag("F4", ["upcoming move", at, move[0]])
                stats["move line checks"] += 1
        if tag in (
            "Constraint",
            "Contact",
            "Crossing",
            "CheckedLoan",
            "AtBranch",
            "Pending",
        ):
            loan = a[tag]
            ref = next((z for z in r["loans"] if z["loan"] == loan["loan"]), None)
            if not ref:
                flag("F4", ["absent loan", loan["loan"]])
                continue
            if x.get("test_borrow"):
                pt = re.fullmatch(r"Point\(Before\(bb(\d+)\[(\d+)\]\)\)", x["witness"])
                pos = list(map(int, pt.groups())) if pt else []
                if (
                    not any(b["end"] == pos and b.get("switch") for b in r["blocks"])
                    or r["sites"][loc(pos)]["line"] != line
                ):
                    flag("M1", ["wrong test", pos])
                stats["test points"] += 1
            if re.search(r"\bL\d+", text + x["brief"]):
                issue = ref["at"][0]
                hit = r["sites"][loc(ref["at"])]["line"]
                points = re.findall(r"bb(\d+)\[", x["witness"].split("to:")[0])
                if points:
                    # Pattern-only loans can travel on FalseEdge. Require
                    # the checked edge *and* an explicit static qualifier.
                    if (
                        loan.get("pattern") or loan.get("imaginary")
                    ) and "Rust" in text:
                        g, reach = controls(r, checked=True)
                    else:
                        g, reach = graph()
                    arrival = int(points[0])
                    stats["loan line checks"] += 1
                    if (
                        hit != loan["line"]
                        or arrival in reach(0, issue)
                        and issue not in reach(arrival)
                        and arrival not in reach(issue)
                    ):
                        flag("F4", [hit, issue, arrival])
        if tag == "Constraint":
            # A drawn tuple field can itself hold an array. Inspect the
            # whole-field column as well as the root on the same row.
            target = loan["target"]["name"]
            nested = bool(p["id"]["projection"]) and target.startswith(place + "[…]")
            if nested and not loan["mutable"] and x.get("test_borrow"):
                # This point is checked against switchInt above. A write
                # after the split tests a different part of the program.
                if ref["place"] != loan["target"]["id"] or (text, x["brief"]) != (
                    f"The immutable borrow of {target} reaches this test, before the paths split.",
                    f"{target}’s immutable borrow reaches the test.",
                ):
                    flag("M1", ["different field at test", target])
                stats["indexed field test points"] += 1
                nested = False
            if (
                binding
                and binding[6:]
                and (
                    ("change it" in text or "change it" in x["brief"])
                    or (
                        (loan["target"]["name"].startswith(place + ".") or nested)
                        and not loan["mutable"]
                        and not loan["through"]
                    )
                )
            ):
                fields = [
                    ident + "." + z
                    for z in binding[6:]
                    if (ident + "." + z).startswith(place + ".")
                ]
                results = {
                    f: {op: probe(op, f, line) for op in ("move", "assign", "mut")}
                    for f in [place, *fields]
                }
                if any("E0425" in answer for ops in results.values() for answer in ops.values()):
                    flag("scope", results)
                holder = None
                if "assign to " in text and " through " in text:
                    holder = direct_holder(r, x, fact.get("holder"), ref["place"], ref["loan"],
                                           line, end, rows, raw, resolved, nodes, records)
                concrete = assignment_field(r, p, ident, loan, ref, text, x["brief"], holder)
                if concrete:
                    written, action = concrete
                    ops = {op: probe(op, written, line, literal_index=True) for op in ("assign", "mut")}
                    whole = results[place]["move" if action == "move" else "assign"]
                    stats["field assignment checks"] += 1
                    if not (
                        ("E0505" in whole if action == "move" else "E0506" in whole)
                        and "E0506" in ops["assign"] and "E0502" in ops["mut"]
                    ):
                        flag("M1", ["field restriction", written, action, whole, ops])
                elif target.startswith(place + ".") and all(
                    "change " + target in t
                    and "borrow " + target + " mutably" in t
                    and ("all of " + place in t or place + " as a whole" in t)
                    for t in (text, x["brief"])
                ):
                    # Only the specified field is denied. Sibling probes
                    # are expected to succeed where the fields are disjoint.
                    stats["field checks"] += 1
                    if "ok" in [
                        results.get(target, {}).get(k) for k in ("assign", "mut")
                    ]:
                        flag("M1", ["writable target", target, results])
                    elif "unreachable" in results.get(target, {}).values():
                        for _, _, start, after, *_ in rows["if"]:
                            if start <= line < after <= end:
                                check = {op: probe(op, target, after) for op in ("assign", "mut")}
                                stats["fallthrough checks"] += 1
                                if "ok" in check.values():
                                    flag("M1", ["writable fallthrough", target, after, check])
                elif nested or target.startswith(place + ".") or any(
                    "ok" in q.values()
                    for f, q in results.items()
                    if f != place and "ok" in [q["assign"], q["mut"]]
                ):
                    flag("M1", results)
        if tag in ("Partial", "PartMoved"):
            if (
                binding
                and place == ident
                and ("still read " in text or "still usable" in x["brief"])
            ):
                fields = [ident + "." + f for f in binding[6:] if "." not in f]
                answers = {f: probe("read", f, line) for f in fields}
                missing = [f for f in fields if answers[f] == "ok" and f not in text]
                rejected = {
                    f["name"]: answers[f["name"]]
                    for f in fact.get("readable_fields", [])
                    if answers.get(f["name"], "").startswith("E")
                }
                if missing or rejected:
                    flag("M3", {"omitted": missing, "rejected": rejected})
            indices = collections.defaultdict(set)
            in_block = collections.defaultdict(set)
            for e in r["events"]:
                if (
                    e["k"] != "Move"
                    or e.get("copy_type")
                    or e["place"]["local"] != local
                ):
                    continue
                for sub in e["place"]["projection"]:
                    if "constant_index" in sub:
                        site = r["sites"][loc(e["at"])]["line"]
                        if site <= line:
                            index = sub["constant_index"]["offset"]
                            indices[site].add(index)
                            if e["move_out"]:
                                in_block[site,e["at"][0]].add(index)
            multiple = {k: sorted(v) for k, v in indices.items() if len(v) > 1}
            if multiple:
                stats["several array moves"] += 1
                key = (r["body"], local)
                if key not in array_exits:
                    array_exits[key] = array_match(r, local, root, rows, graph())
                proof = array_exits[key]
                if proof:
                    # One move can be certain even though other arms
                    # or reaching predecessors move further components.
                    names, states = proof
                    lane = n.get("data-rv-leg")
                    position = lane, line, end
                    expected = states.get(position)
                    kind = "branch_line" if lane else "line"
                    decoded = [slot_reading(s, ident, names, i)
                               for i, s in enumerate((text, x["brief"]))]
                    if (not expected or place != ident or n.get("data-rv-var") != ident
                            or n.get("data-rv-kind") != kind
                            or "g=" + (lane or "") not in n.get("data-rv-mark", "").split(";")
                            or decoded != [expected, expected]):
                        flag("M5", [position, names, sorted(expected or ()),
                                    [sorted(v or ()) for v in decoded]])
                    else:
                        stats["array match exits"] += 1
                else:
                    # Preserve the single-index alarm without positive
                    # path evidence. Check the other style, coordination,
                    # repetition and missing indices even without "was".
                    def omitted(s):
                        shown = [int(i) for i in re.findall(r"\[(\d+)\]", s)]
                        return (len(shown) != len(set(shown))
                                or any(set(v)-set(shown) for v in multiple.values())
                                or (" and " not in s and any(len(v)>1 for v in in_block.values()))
                                or not (" and " in s or " or " in s))
                    if (re.search(r"\[\d+\] (?:was )?moved out", text)
                            or omitted(text) or omitted(x["brief"])):
                        flag("M5", multiple)
    return name, out, stats


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("cache", type=Path, nargs="+")
    p.add_argument("--tests", type=Path, default=Path("rustviz-plugin/tests"))
    for opt in ("combos", "generated", "examples", "work", "output"):
        p.add_argument("--" + opt, type=Path, required=True)
    p.add_argument("--jobs", type=int, default=12)
    args = p.parse_args()
    driver_version = hashlib.sha256(
        Path(__file__).with_name("rv3_attachment_hir.rs").read_bytes()
    ).digest()
    sysroot = subprocess.check_output(
        ["rustc", "--print", "sysroot"], text=True
    ).strip()
    (args.work / "probes").mkdir(parents=True, exist_ok=True)
    lib = sysroot + "/lib"
    subprocess.run(
        [
            "rustc",
            "--edition",
            "2024",
            Path(__file__).with_name("rv3_attachment_hir.rs"),
            "-L",
            lib,
            "-C",
            "link-args=-Wl,-rpath," + lib,
            "-o",
            args.work / "hir",
        ],
        check=True,
    )
    stats = collections.defaultdict(collections.Counter)
    jobs = [
        (f, str(f.relative_to(folder))[:-2])
        for folder in args.cache
        for f in sorted(folder.glob("**/*.rs.z"))
    ]
    with ProcessPoolExecutor(
        args.jobs, mp_context=multiprocessing.get_context("fork")
    ) as pool, args.output.open("w") as out:
        for name, issues, s in pool.map(program, jobs, chunksize=4):
            group = (
                "book"
                if name.startswith("book/")
                else (
                    "combos"
                    if name.startswith("combos/")
                    else (
                        "generated"
                        if name.startswith("generated/seed")
                        else "examples" if name.startswith("generated/") else "other"
                    )
                )
            )
            stats[group].update(s)
            stats[group].update(programs=1, affected=bool(issues))
            for item in issues:
                print(json.dumps(item, ensure_ascii=False), file=out, flush=True)
    for suite, total in stats.items():
        print(suite, dict(sorted(total.items())))
    if any(z["affected"] for z in stats.values()):
        sys.exit(1)
