"""Check final drop statements against static and elaborated MIR together.

A runtime operation isn't necessarily at the static Drop terminator. Check
the original place, normal edges, compiler-generated pointer, guard and
all the retained child drops. Do not use the product's selected decision.
"""
import re
from rv3_inventory import runtime_place, postdominates, unoccupied, loc
from rv3_flag_words import neighbors
from rv3_observe import only, quote
from rv3_paths import check_path, written_row, outcomes
from rv3_departures import routes
from rv3_contact import field_at


def covers(parent, child):
    if child is None or parent["local"] != child["local"]:
        return False
    prefix = parent["projection"]
    return child["projection"][:len(prefix)] == prefix


def ord_name(i):
    if i < 10:
        return "first second third fourth fifth sixth seventh eighth ninth tenth".split()[i]
    suffix = "th" if 11 <= (i + 1) % 100 <= 13 else {1: "st", 2: "nd", 3: "rd"}.get((i + 1) % 10, "th")
    return str(i + 1) + suffix


def field_label(b, slot, i, default=None):
    # HIR's field spelling or the actual aggregate definition. For a
    # tuple the field number is itself the source name.
    l = slot["local"]
    a = {tuple(e["aggregate"]["fields"]) for j in b.defs[l] if
         (e := b.events[j])["place"] == slot and e.get("aggregate") and
         e["aggregate"]["kind"] == "struct"}
    if len(a) == 1:
        fields = next(iter(a))
        return fields[i] if i < len(fields) else None
    if not slot["projection"] and b.v[l].get("product_fields", 0) > i and b.v[l]["ty"].startswith("("):
        return str(i)
    return default


def subject_name(b, p, m):
    l = p["local"]
    if (b.body, l) in b.d.iterators and not p["projection"] and m.handle in b.d.temp_bindings:
        return "this iterator"
    name = b.root(l)
    if name is None:
        if b.scratch(l) and not p["projection"] and m.handle in b.d.temp_bindings:
            return "this temporary"
        return
    # A rendered subscript distinguishes shadowed bindings. Check
    # against the resolved declaration, never against a shared prefix.
    col = m.column
    if not col:
        return
    root = col.lstrip("*").partition(".")[0]
    if root.rstrip("₀₁₂₃₄₅₆₇₈₉") != name:
        return
    label = root
    parent = dict(local=l, projection=[])
    for step in p["projection"]:
        if step == "deref":
            label = "*" + label
        elif isinstance(step, dict) and "field" in step:
            index = step["field"]
            ids = tuple(q["field"] for q in parent["projection"] if isinstance(q, dict) and "field" in q)
            path=ids+(index,)
            members=b.d.members[m.binding]
            hir=field_at(members,path)
            field = field_label(b, parent, index, hir)
            if field is None or path in members and hir!=field:
                return
            label += "." + field
        else:
            return
        parent["projection"].append(step)
    if col not in (label, root):
        return
    if not p["projection"] and m.binding and m.binding.local == l:
        from rv3_contact import declaration_name
        return declaration_name(b, m.binding, m.handle, root)
    return label


def failed_binding(b, site, m):
    """A failed let-else can destroy the scrutinee on entry to else."""
    rt = routes(b.d, b.raw)
    rec = rt.failures.get(m.lane.split("/")[-1])
    if not rec:
        return False
    opening, right, line, _, _, _, start, stop, _, _, *pattern = rec
    a, z = b.site(site)["span"]
    if m.line != line or not right <= a < z <= stop:
        return False
    q = b.events[site]["place"]
    if not b.scratch(q["local"]):
        return False
    x, y = b.v[q["local"]]["source"]["callsite"]
    if not start <= x < y <= opening:
        return False
    for _, _, k, to, _ in outcomes(b, b.events[site]["at"][0]):
        test = b.sites["bb%d[%d]" % tuple(b.blocks[k]["end"])]
        l, h = test["span"]
        if not pattern[0] <= l < h <= pattern[1]:
            continue
        # Check normal execution into that block. No other arm can
        # reach this site and no else body action has preceded it.
        bb = to
        seen = set()
        while bb not in seen:
            seen.add(bb)
            if bb == b.events[site]["at"][0]:
                return True
            data = b.blocks[bb]
            if not any(True for _ in b.peers(data["end"], "DropSite")):
                break
            edges = [u for u, _ in data["targets"] if not b.blocks[u]["cleanup"]]
            if len(edges) != 1 or edges[0] == to:
                break
            bb = edges[0]
    return False


def distinct_arrival(b, site):
    """Some lines end a scrutinee on several different edges.

    If another static occurrence can use the same column and row,
    demand a selector for the occurrence with a distinguishing test.
    A general statement on the common trunk cannot replace an arm's
    own account of the destruction.
    """
    op = b.events[site]
    at = op["at"][0]
    here = written_row(b, site)
    for other in b.users[op["place"]["local"]]:
        then = b.events[other]
        if (other != site and then["k"] == "DropSite" and then["place"] == op["place"]
                and not b.rows[other]["rule"] and written_row(b, other) == here
                and set(outcomes(b, at)).difference(outcomes(b, then["at"][0]))):
            return True
    return False


def path_context(b, site, view, departure=None):
    """Require a physical occupant and the static scope on its lane."""
    m = view.m
    if m.role != "dot" or not m.binding:
        return
    rt = routes(b.d, b.raw)
    if not rt.lane(m, departure.span if departure else None):
        return
    natural = written_row(b, site)
    if departure is None:
        if m.line != natural and not failed_binding(b, site, m):
            return
    elif m.line not in (natural, departure.line):
        return
    label = subject_name(b, b.events[site]["place"], m)
    if label is None:
        return

    def predicate(mark, words, start, size):
        if any(prefix for prefix, _ in words[start+1:start+size]):
            return False
        head = words[start][0]
        if not head and mark.line == natural and distinct_arrival(b, site):
            return False
        if departure is not None and mark.line != departure.line and not re.search(r"\bL\d+", head):
            return False
        return check_path(b, site, mark, head, departure)
    return label, predicate


def selected_tags(b, point, slot):
    """Last effective tag tests on *all* paths to this use.

    A payload may have moved without changing the tag. Carry the set
    of moves since each test so an intact value cannot be inferred on
    an edge on which some of the payload went away.
    """
    todo = [(tuple(point), frozenset())]
    seen = set()
    while todo:
        current, moved = todo.pop()
        if (current, moved) in seen:
            continue
        seen.add((current, moved))
        k, i = current
        before = [(k, i-1)] if i else b.pred[current]
        if not before or current == (0, 0):
            yield None
            return
        for prior in before:
            block = b.blocks[prior[0]]
            flag = block.get("tested")
            if not i and flag and not flag["projection"] and block.get("switch"):
                test = only(b.defs[flag["local"]])
                if test is not None:
                    discr = b.events[test]
                    if (discr["at"][0] == prior[0] and discr["place"] == flag
                            and discr.get("op") == "Discriminant" and discr.get("input") == slot):
                        if any(b.events[n]["place"]["local"] == slot["local"] and
                               b.events[n]["k"] in {"Assignment", "Move", "Borrow", "Reservation"}
                               for s in range(discr["at"][1]+1, prior[1]+1)
                               for n in b.at.get(f"bb{prior[0]}[{s}]", ())):
                            yield None
                            return
                        tags = [t for t in discr["variants"] or ()
                                if dict(block["switch"]).get(t["tag"], block["otherwise"]) == k]
                        if not tags:
                            yield None
                            return
                        yield discr["variants"], tags, moved
                        continue
            also = moved
            for n in b.at.get(f"bb{prior[0]}[{prior[1]}]", ()):
                e = b.events[n]
                if e["place"]["local"] != slot["local"]:
                    continue
                if e["k"] == "Move" and e["place"] != slot and covers(slot, e["place"]):
                    also = also | {n}
                elif (e["k"] in {"CallResult", "Assignment", "Move", "Reservation", "DropSite", "ScopeEnd"}
                      or e["k"] == "Borrow" and e["kind"] != "Shared"):
                    yield None
                    return
            todo.append((prior, also))


def gate_scope(b, e, run, graph):
    """Compare the original enum test to the elaborator's complete dispatch."""
    gate = run["variant_gate"]
    at = e["at"]
    k = run["runtime"][0]
    switch = graph.get(gate["switch"])
    if (not switch or not gate["tags"] or gate["flag"] < len(b.v)
            or gate["subject"] != e["place"] or run["place"] != e["place"]
            or run["guard"] or switch["cleanup"] or switch["op"] != "switch"
            or switch.get("dispatch") != gate
            or {u for u, bb in graph.items() if k in bb["targets"]} != {gate["switch"]}
            or any(v["target"] not in switch["targets"] for v in gate["tags"])
            or not postdominates(b.raw, at, gate["switch"])):
        return
    dispatch = sorted((x["variant"], x["name"], x["tag"]) for x in gate["tags"])
    status = set()
    for item in selected_tags(b, at, e["place"]):
        if not item:
            return
        variants, active, moved = item
        if dispatch != sorted((x["index"], x["name"], x["tag"]) for x in variants):
            return
        branches = {v["target"] == k for x in active for v in gate["tags"] if x["tag"] == v["tag"]}
        if True in branches and moved:
            return
        status.update(branches)
    if True in status:
        return "depends on variant" if False in status else "selected"


def payload_dispatch(b, e, run, graph):
    """Every path to a downcast drop must choose its own variant first.

    Work backwards within the original terminator's scope. Multiple
    predecessors may be alternative *other* fields, but no one of
    them can bypass the dispatch on this exact enum.
    """
    p = runtime_place(b.raw, run)
    if not p or not covers(e["place"], p):
        return
    steps = []
    for j, part in enumerate(p["projection"]):
        if j >= len(e["place"]["projection"]) and isinstance(part, dict) and "downcast" in part:
            steps.append((dict(local=p["local"], projection=p["projection"][:j]), part["downcast"]))
    if not steps:
        return ()
    current = run["runtime"][0]
    result = []
    for scope, variant in reversed(steps):
        todo = [current]
        seen = set()
        tests = set()
        while todo:
            k = todo.pop()
            if k in seen:
                continue
            seen.add(k)
            pred = [x for x in graph.values() if k in x["targets"]]
            if not pred or not k:
                return
            for test in pred:
                if test["at"] != e["at"] or test["cleanup"]:
                    return
                dispatch = test.get("dispatch")
                if not dispatch or dispatch["subject"] != scope:
                    todo.append(test["bb"])
                    continue
                if (test["op"] != "switch" or dispatch["switch"] != test["bb"]
                        or dispatch["flag"] < len(b.v) or not dispatch["tags"]
                        or any(tag["target"] not in test["targets"] for tag in dispatch["tags"])
                        or {tag["variant"] for tag in dispatch["tags"] if tag["target"] == k} != {variant}):
                    return
                tests.add(test["bb"])
        current = only(tests)
        if current is None:
            return
        tag = only(x for x in graph[current]["dispatch"]["tags"] if x["variant"] == variant)
        if not tag:
            return
        result.append(tag["name"])
    return tuple(reversed(result))


def verify_retained(b, e, run, graph):
    if run["cleanup"] or not run["glue"]:
        return
    k = run["runtime"][0]
    data = graph.get(k)
    if not data or data["at"] != e["at"] or data["cleanup"] or data["op"] != "drop":
        return
    guard = run.get("guard")
    if run.get("variant_gate"):
        if not gate_scope(b, e, run, graph):
            return
    elif guard:
        switch = graph[guard["switch"]]
        identity = dict(local=guard["flag"], on=guard["on"], off=guard["off"])
        if (switch["at"] != e["at"] or switch["op"] != "switch" or switch["cleanup"]
                or switch.get("flag") != identity
                or guard["flag"] < len(b.v)
                or guard["on"] != k or guard["off"] == k
                or {u for u, bb in graph.items() if k in bb["targets"]} != {guard["switch"]}
                or set(switch["targets"]) != {guard["on"], guard["off"]}):
            return
    elif not postdominates(b.raw, e["at"], k):
        return
    if payload_dispatch(b, e, run, graph) is not None:
        return runtime_place(b.raw, run)


def whole(b, site, view, label, read, guard):
    e = b.events[site]
    subject = quote(label)
    if guard:
        return read(
            "Rust checks a drop flag and drops " + subject + r" only if (?:it still holds a value|initialized)\.",
            (r"[Tt]his temporary" if label == "this temporary" else subject) + r" dropped if initialized\.")
    if e["replace"]:
        if not e["normal"] or not only(j + 1 for j in b.peers(e["normal"], "Assignment", e["place"])):
            return
        if any(" reassignment, " in text for text in view.m.words):
            from rv3_overwrites import sequence, step
            if not all(sequence(b, view.m, text) for text in view.m.words):
                return
            hit = read("Rust drops the old value in " + subject + r"\.",
                       "old value in " + subject + r" dropped\.")
            if hit and all(step(b,site,view.m,words[start][0])
                           for words,(start,_) in zip(view.words,hit[1:],strict=True)):
                return hit
            return
        return read("Rust drops the old value in " + subject + r" before replacing it\.",
                    "[Oo]ld value in " + subject + r" dropped\.")
    if label == "this iterator":
        return read(r"Rust drops this iterator here\.", r"[Tt]his iterator dropped\.")
    if label == "this temporary":
        ty = b.v[e["place"]["local"]]["ty"]
        if (g := re.match(r"(?:std|core)::cell::(RefMut|Ref)<", ty)):
            result = read("Rust drops the temporary " + g[1] + r" guard here\.",
                          "[Tt]he " + g[1] + r" guard is dropped\.")
            if result:
                return result
        return read(r"Rust drops this temporary here\.", r"[Tt]his temporary dropped\.")
    if not e["place"]["projection"]:
        if " is dropped. Then " in view.m.words[0]:
            from rv3_before_lender import ordered
            if (proof := ordered(b, view.m)) and proof[2] == site:
                return read([r"Then " + subject + r" goes out of scope\.", r"Its resource is dropped\."],
                            [r"Then " + subject + r" goes out of scope\.", r"Resource dropped\."])
        named = read([subject + r" goes out of scope\.", r"Its (?:resource|value) is dropped\."],
                     [subject + r" goes out of scope\.", r"(?:Resource|Value) dropped\."])
        if named:
            return named
    return read("Rust drops " + subject + r" here\.", subject + r" dropped\.")


def box_drop(b, site, label, read, pieces, runs, allocations):
    """Check Box::drop separately from drops of its pointee."""
    drop = only(allocations)
    e = b.events[site]
    p = e["place"]
    if not drop or not postdominates(b.raw, e["at"], drop["bb"]):
        return
    call = drop["box"]
    if (not call or call["receiver"] < len(b.v) or call["borrow"][0] != drop["bb"]
            or call["method"] not in {"std::ops::Drop::drop", "core::ops::drop::Drop::drop"}
            or runtime_place(b.raw, call) != p):
        return
    name = quote(label)
    if e["replace"]:
        from rv3_overwrites import same_place
        if same_place(b, site) is None:
            return
        full = ["Rust runs the Box destructor for the old value in " + name + r"\."]
        brief = ["Box destructor for the old value in " + name + r" runs\."]
    else:
        full = ["Rust runs the Box destructor for " + name + r" here\."]
        brief = ["Box destructor for " + name + r" runs\."]
    inside = dict(local=p["local"], projection=p["projection"] + ["deref"])
    if not pieces:
        if inside not in e["absent"] or inside in e["initialized"]:
            return
        from rv3_box_layout import payload_size
        size = payload_size(b, p)
        if size is None:
            return
        if size in (0, "unknown"):
            full.append("The contents of " + name + r" aren’t dropped\.")
            brief.append("No drop of " + name + r"’s contents\.")
        else:
            full.append("Rust frees the Box allocation for " + name + r" without dropping its contents\.")
            brief.append("Only the Box allocation for " + name + r" is freed\.")
    elif pieces == [inside] and b.events[runs[0]]["guard"]:
        # verify_retained identified the exact switch, drop and
        # payload place. The normal edge of this drop and the skip edge
        # of this switch must both lead to the same allocation destructor.
        run = b.events[runs[0]]
        guard = run["guard"]
        graph = {bb["bb"]: bb for bb in b.raw["runtime_graph"]}
        first = graph[run["runtime"][0]]
        normal = [t for t in first["targets"] if t in graph and not graph[t]["cleanup"]]
        if (not postdominates(b.raw, e["at"], guard["switch"])
                or guard["off"] != drop["bb"] or normal != [drop["bb"]]):
            return
        full.insert(0, r"Rust checks a drop flag and drops \*" + name + r" only if it still holds a value\.")
        brief.insert(0, r"\*" + name + r" dropped if initialized\.")
    else:
        return
    return read(full, brief)


def split(b, site, label, read, pieces, runs, mark, graph, departure=None):
    e = b.events[site]
    q = e["place"]
    # No ancestor and descendant destructor in the same partition.
    if q in pieces or any(covers(p, other) or covers(other, p)
                          for j, p in enumerate(pieces) for other in pieces[j+1:]):
        return
    if any(a == q or any(covers(a, p) or covers(p, a) for p in pieces)
           for a in e["absent"] if a not in e["initialized"]):
        return
    subject = quote(label)
    guarded = any(b.events[k]["guard"] for k in runs)
    if guarded:
        receipt = read("Rust checks a drop flag to drop only the initialized parts of " + subject + r"\.",
                       "[Oo]nly initialized parts of " + subject + r" dropped\.")
        if receipt:
            return receipt
    paths = [p["projection"][len(q["projection"]):] for p in pieces]
    if guarded and len(paths) == 1 and len(paths[0]) == 2 and "downcast" in paths[0][0]:
        step = paths[0]
        run = b.events[runs[0]]
        tag = only(payload_dispatch(b, e, run, graph))
        if tag and step[1] == {"field": 0}:
            if label == "this temporary":
                pair = [r"Rust checks this temporary’s variant\.",
                        "For " + quote(tag) + r", Rust drops the payload only if its flag is set\."]
                result = read(pair, pair)
                if result:
                    return result
            if (not q["projection"] and tag == "Some" and
                    b.v[q["local"]]["ty"].startswith("std::option::Option<")):
                part = ("String in " if run.get("type") == "std::string::String" else "Some part of ") + subject
                result = read(["Rust checks the variant of " + subject + r" to decide what to drop\.",
                               "Rust drops the " + part + r" only if its drop flag is set\."],
                              ["Rust checks the variant of " + subject + r"\.",
                               "The " + part + r" dropped only if its flag is set\."])
                # A residual leaves on the same row as successful evaluation.
                # Require its own tested path even if the dot is on that row.
                if (result and departure and departure.residual
                        and "?" not in b.by_target[result[0]].words[0][result[1][0]][0]):
                    return
                if result and neighbors(b.by_target[result[0]], label, [result], replace=e["replace"]):
                    return result
    if any(any(isinstance(s, dict) and "downcast" in s for s in path) for path in paths):
        result = read("Rust checks which parts of " + subject + r" still need dropping\.",
                      "[Oo]nly initialized parts of " + subject + r" are dropped\.")
        if result:
            return result
        # E.g. a pair of Options whose second field has been split
        # into its enum arms. The parent group still consists of
        # distinct fields even when each has its own dispatch.
        if all(path and isinstance(path[0], dict) and "field" in path[0] for path in paths):
            return read("Rust drops the initialized fields of " + subject + r" separately\.",
                        "[Ii]nitialized fields of " + subject + r" dropped\.")
    if all(p["projection"][len(q["projection"]):] and
           all(isinstance(x, dict) and "field" in x for x in p["projection"][len(q["projection"]):])
           for p in pieces):
        if b.root(q["local"]):
            # A list on the root can be the entire receipt for a
            # split drop. Check every retained child and its own
            # guard in projection order, not an arbitrary one.
            fields = []
            for p, k in zip(pieces, runs, strict=True):
                name = subject_name(b, p, mark)
                if not name or not name.startswith(label + "."):
                    break
                # Runtime MIR supplies field spellings independently of the
                # HIR owner and the pre-elaboration aggregate. Check the
                # complete chain on the retained place, even if two fields
                # have the same type and both use a guard.
                run = b.events[k]
                if p==run["place"] and name.split(".")[1:]!=run.get("fields"):
                    break
                flag = " only if it still holds a value" if run["guard"] else ""
                fields.append((tuple(x["field"] for x in p["projection"][len(q["projection"]):]),
                               "Rust drops " + quote(name) + flag + r"\."))
            else:
                listing = [w for _, w in sorted(fields)]
                receipt = read(listing, listing)
                if receipt:
                    return receipt
        receipt = read("Rust drops the initialized fields of " + subject + r" separately\.",
                       "[Ii]nitialized fields of " + subject + r" dropped\.")
        if receipt:
            return receipt
        for skipped in e["absent"]:
            if skipped in e["initialized"] or not covers(q, skipped):
                continue
            path = skipped["projection"][len(q["projection"]):]
            if len(path) != 1 or "field" not in path[0]:
                continue
            i = path[0]["field"]
            name = field_label(b, q, i)
            if name is None:
                continue
            title = ("the " + ord_name(i) + " field" if name == str(i) else "field " + name)
            field = quote(title) + " of " + subject
            receipt = read("Rust skips " + field + r" and drops the remaining initialized fields\.",
                           "[Ii]nitialized fields dropped, skipping " + field + r"\.")
            if receipt:
                return receipt
    return read("Rust drops the remaining initialized parts of " + subject + r" separately\.",
                "[Ii]nitialized parts of " + subject + r" dropped\.")


def empty(b, site, label, read, graph):
    e = b.events[site]
    q = e["place"]
    if e["replace"] or not e["tracked"] or not e["drop_live"] or e["drop_origins"]:
        return
    if any(x["op"] in ("drop", "box", "call") and x["at"] == e["at"]
           and not x["cleanup"] for x in graph.values()):
        return
    # A missing part in a union does not certify that everything
    # is gone. Follow the discriminant edges through the merge.
    if not (q in e["absent"] and not e["initialized"] or
            unoccupied(b.raw, e, b.events, b.defs)):
        return
    subject = quote(label)
    result = read([subject + r" goes out of scope\.", r"Nothing is left to drop\."],
                  [subject + r" leaves scope\.", r"Nothing dropped\."])
    if result:
        return result
    l = q["local"]
    if q["projection"]:
        return
    if b.v[l]["arg"]:
        result = read([r"[Pp]arameter " + subject + r" goes out of scope when the function returns\.",
                       r"Nothing is left to drop\."],
                      [subject + r" goes out of scope on return\.", r"Nothing dropped\."])
        if result:
            return result
    if b.v[l]["ty"] != "std::option::Option<std::string::String>":
        return
    tags = {val for kind, val, k, to, j in outcomes(b, e["at"][0]) if kind == "variant"
            and b.events[j]["input"] == q}
    if tags == {"None"}:
        return read("[Tt]he None variant of " + subject + r" has nothing left to drop\.",
                    "[Nn]othing to drop in " + subject + r"’s None variant\.")
    payload = dict(local=l, projection=[dict(downcast=1), dict(field=0)])
    if payload not in e["absent"] or not any(
            b.events[n]["place"] == payload and b.events[n].get("move_out") for n in b.kind["Move"]):
        return
    if tags == {"Some"}:
        result = read(["[Aa]ny String in " + subject + r" was moved out\.",
                       "There’s nothing left in " + subject + r" to drop\."],
                      subject + r" has no String left to drop\.")
        if result:
            return result
    return read([subject + r" goes out of scope\.",
                 r"Any String it held was moved out, so nothing is dropped\."],
                [subject + r" leaves scope\.", r"No String left to drop\."])


def scrutinee_fates(b, e, runs, graph):
    """Read a match temporary with one normal successor per discriminant.

    Compare the tag table from the original pattern's MIR against the
    elaborated graph, including tags that never enter a destructor. A
    member is identified by its downcast, its field index and its name.
    """
    q = e["place"]
    if (not runs or q["projection"] or not b.scratch(q["local"]) or e["replace"]
            or not e["drop_live"] or not e["tracked"]):
        return
    # A source arm may already have selected the only reachable
    # destructor. There is then no choice left on this lane.
    if (len(runs) == 1 and b.events[runs[0]]["variant_gate"]
            and gate_scope(b, e, b.events[runs[0]], graph) == "selected"):
        return
    group = {bb: x for bb, x in graph.items() if x["at"] == e["at"] and not x["cleanup"]}
    test = only(x for x in group.values() if x["op"] == "switch")
    if (not test or not postdominates(b.raw, e["at"], test["bb"])
            or any(x["op"] not in {"switch", "drop", "goto"} for x in group.values())):
        return
    table = test.get("dispatch")
    if (not table or table["subject"] != q or table["switch"] != test["bb"]
            or table["flag"] < len(b.v)):
        return
    mirrors = [x["variants"] for x in b.events if x.get("op") == "Discriminant"
               and x.get("input") == q and x["variants"]]
    if not mirrors or any(t != mirrors[0] for t in mirrors):
        return
    tags = table["tags"]
    variants = mirrors[0]
    if ([(x["variant"], x["name"], x["tag"]) for x in tags]
            != [(x["index"], x["name"], x["tag"]) for x in variants]
            or any(x["destructor"] for x in variants)
            or not {x["target"] for x in tags} <= set(test["targets"])):
        return
    operations = {b.events[i]["runtime"][0]: b.events[i] for i in runs}
    bypass, seen, expected = set(), set(), []
    for tag, variant in zip(tags, variants):
        target = tag["target"]
        head = "For " + tag["name"] + ", Rust "
        if target not in group:
            if graph[target]["cleanup"]:
                return
            bypass.add(target)
            expected.append(quote(head + "skips this temporary."))
            continue
        op = operations.get(target)
        if (not op or op["guard"] or not op["glue"] or op["cleanup"]
                or op["variant_gate"] not in (None, table)
                or {k for k, v in graph.items() if target in v["targets"]} != {test["bb"]}):
            return
        end = only(k for k in group[target]["targets"] if not graph[k]["cleanup"])
        if end is None or end in group:
            return
        seen.add(target)
        bypass.add(end)
        p = runtime_place(b.raw, op)
        if p == q and not op["fields"]:
            what = "this temporary"
        elif p in variant["parts"] and len(op["fields"]) == 1:
            j = variant["parts"].index(p)
            if j not in variant["glue"] or p["projection"] != [{"downcast": tag["variant"]}, {"field": j}]:
                return
            field, = op["fields"]
            if field == str(j):
                what = ("the " + ord_name(j) + " field of this temporary" if j < 3
                        else "field number %d in this temporary" % (j + 1))
            elif field.isidentifier():
                what = "field " + field + " of this temporary"
            else:
                return
        else:
            return
        expected.append(quote(head + "drops " + what + "."))
    if len(bypass) == 1 and seen == set(operations):
        return expected


def drops(b):
    graph = {bb["bb"]: bb for bb in b.raw["runtime_graph"]}
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        e = b.events[i]
        q = e["place"]
        runs = list(b.peers(e["at"], "RuntimeDrop"))
        allocation = [x for x in graph.values() if x["at"] == e["at"] and not x["cleanup"]
                      and x["op"] == "box"]
        # The occurrence list must account for the entire retained
        # subtree. In particular, a conditional child may not vanish
        # just because another child of the same site has a caption.
        calls = {x["bb"] for x in graph.values() if x["at"] == e["at"] and not x["cleanup"]
                 and x["op"] == "drop"}
        if (len(calls) != len(runs) or calls != {b.events[k]["runtime"][0] for k in runs}):
            continue
        fates = scrutinee_fates(b, e, runs, graph)
        places = [verify_retained(b, e, b.events[k], graph) for k in runs]
        if not fates and not all(covers(q, p) for p in places):
            continue
        guarded = any(b.events[k]["guard"] for k in runs)
        if fates:
            shape = "per scrutinee variant"
        elif any(b.events[k]["variant_gate"] for k in runs):
            if len(runs) != 1 or allocation or e["replace"]:
                continue
            shape = ("whole" if gate_scope(b, e, b.events[runs[0]], graph) == "selected"
                     else "depends on variant")
        elif allocation:
            shape = "allocation"
        elif len(places) == 1 and places[0] == q:
            shape = "whole"
        elif not places:
            shape = "no runtime destructor"
        elif q not in places:
            shape = "parts"
        else:
            continue
        if shape == "no runtime destructor" and not q["projection"] and b.v[q["local"]]["arg"]:
            from rv3_destruction_words import option
            if option(b, i, graph):
                continue
        departures = routes(b.d, b.raw).origins(e["at"])
        if (shape=="whole" and not guarded and not q["projection"] and not e["replace"]
                and len(departures)==2 and all(k and k.residual for k in departures)):
            from rv3_patterns import expanded_drop
            hits=expanded_drop(b,i,departures)
            if hits:
                b.record([i,*runs],hits[0],"early destructor in repeated question argument",
                         rows={k.line:"return on this departure" for k in departures})
                continue
        citations = []
        for exit in sorted(departures, key=lambda x: x.write if x else ()):
            for t in b.participants[q["local"]]:
                ctx = path_context(b, i, t, exit)
                if not ctx:
                    continue
                label, context = ctx

                def read(x, y):
                    return t.match(x, y, context=context)

                if shape == "per scrutinee variant":
                    c = label == "this temporary" and read(fates, fates)
                elif shape == "depends on variant":
                    c = label == "this temporary" and read(
                        r"Rust must check the variant before dropping this temporary\.",
                        r"Dropping this temporary requires a variant check\.")
                elif shape == "allocation":
                    c = box_drop(b, i, label, read, places, runs, allocation)
                elif shape == "whole":
                    c = whole(b, i, t, label, read, guarded)
                elif shape == "parts":
                    c = split(b, i, label, read, places, runs, t.m, graph, exit)
                else:
                    c = empty(b, i, label, read, graph)
                if not c and shape in ("whole", "parts", "no runtime destructor"):
                    from rv3_destruction_words import revised
                    c = revised(b, i, t, label, context, shape, places, runs, graph)
                if c:
                    citations.append(c)
                    break
        if citations and len(citations) == len(departures):
            rows = {k.line:"return on this departure" for k in departures if k}
            for target,*_ in citations:
                m = b.by_target[target].m
                if m.lane and failed_binding(b,i,m):
                    rows[m.line] = "failed let-else"
            if shape == "allocation" and not places:
                from rv3_box_layout import payload_size
                if payload_size(b, q) in (0, "unknown"):
                    shape = "Box after a payload move"
            b.record([i, *runs], citations, "drop " + shape + (" with flag" if guarded else ""),rows=rows)


def single_runtime(b,site):
    """A definitely live original place and one unconditional destructor."""
    e = b.events[site]
    q = e["place"]
    if (not e["tracked"] or e["replace"] or not e["glue"] or q not in e["initialized"]
            or q in e["absent"]):
        return
    n = only(j for j in b.at[loc(e["at"])] if b.events[j]["k"]=="RuntimeDrop"
             and not b.events[j]["cleanup"])
    if n is None:
        return
    d = b.events[n]
    graph = {bb["bb"]:bb for bb in b.raw["runtime_graph"]}
    bb = only(k for k,v in graph.items() if v["at"]==e["at"] and
              not v["cleanup"] and v["op"] in ("drop","box"))
    if (bb is None or bb!=d["runtime"][0] or not d["glue"] or d["guard"] or d["variant_gate"]
            or d["place"]!=q or graph[bb]["op"]!="drop"):
        return
    if verify_retained(b,e,d,graph)==q:
        return n
