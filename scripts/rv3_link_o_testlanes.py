"""A loan ending in the test or guard attached to a branch lane.

A later operand can have its own call, switch or pattern binding before
entering the arm. A failed let pattern can end a loan on the edge into
cleanup just before its else block. Require the chosen edge, the full
path to the test and the exact HIR bounds for that physical branch.
"""
from rv3_borrows import FORMATTERS, erased, issued, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import anchors, on_site, resolved_use
from rv3_end_origins import at_edge, switch
from rv3_inventory import loc
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, names, unique
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference, unique_path
from rv3_link_o_alternatives import explicit
from rv3_link_o_fallthrough import surrounds, test
from rv3_link_o_options import fixed_input
from rv3_link_o_projections import binding
from rv3_link_o_testends import denotation, extraction, from_test
from rv3_link_phases import reservation
from rv3_link_possible import distinct, origin
from rv3_observe import LEND, READS, only, quote
from rv3_paths import joint, outcomes, written_row
from rv3_transfers import using


def holder(b, i, a):
    q = b.events[i]
    slot = q["store"]["local"]
    v = b.v[slot]
    w = b.events[a]
    if (b.site(i) != b.site(a) or w["successor"] is not None or v["guard_ref"]
            or not v["ref"] or not v["ty"].startswith("&")
            or v["ty"].startswith("&mut ") == (q["kind"] == "Shared")):
        return
    if b.scratch(slot):
        if reference(b, i) == a:
            return ""
        return
    if q["k"] != "Borrow" or not v["user"] or not v.get("pattern"):
        return
    keys = {(t.m.binding, label) for t, label in anchors(b, slot) if t.m.role == "dot"
            and binding(b, t.m.binding, slot)}
    pair = only(keys)
    if pair:
        key, label = pair
        start, stop = v["source"]["span"]
        if start <= key.start < key.stop <= stop:
            return " created for " + label


def failure(b, n, m, lanes):
    """Trace cleanup at the trailing semicolon into the diverging block."""
    e = b.events[n]
    checked = test(b, n)
    if not checked or checked[0] != "None" or outcomes(b, e["at"][0]):
        return
    steps = checked[1]
    span = tuple(b.site(n)["span"])
    f = only(r for r in b.d.hir["failure"] if r[4] == b.owner and f"{r[5]}.0" == lanes[-1])
    if (not f or f[2] != m.line or f[10:12] != span or b.site(steps[0])["span"] != list(span)
            or not surrounds(b, lanes[:-1], f[6:8]) or b.d.source[f[1]:f[7]] != b";"
            or not only(h for h in b.d.hir["initializer"] if h[4:] == f[4:]
                        and h[:2] == tuple(b.site(steps[1])["span"]))):
        return
    before = tuple(e["at"])
    point = tuple(e["successor"])
    seen = set()
    while point not in seen:
        k, j = point
        bb = b.blocks[k]
        site = b.sites.get(loc(point))
        if (not site or not bb["real"] or bb["cleanup"] or site["lowering"]
                or not j and b.pred.get(point) != {before}):
            return
        if site["macros"]:
            # Only the boundary of the failure block is relevant. An
            # expanded formatter can start there. Require the first
            # formatter operation in this same block, its expansion
            # and the source statement entirely inside this else.
            x, y = site["callsite"]
            exp, name = site["macros"][-1]
            op = only(b.peers(bb["end"], "CallResult"))
            if (not seen or len(site["macros"]) != 1 or name not in FORMATTERS
                    or not f[0] < x < y < f[1] or op is None or b.events[op]["at"][1] < j
                    or macro_call(b, op) != (exp, name, (x, y))
                    or not (bb["callee"] or "").startswith("core::fmt::rt::Argument::")
                    or bb["callee"] != b.events[op]["callee"]
                    or not any(h[:2] == (x, y) for h in b.d.hir["stmt"])
                    or not any(h[4] == b.owner and h[:2] == (x, y) for h in b.d.hir["application"])):
                return
            case = decision(b, e["at"][0], e["successor"][0])[0]
            return "let-else cleanup", [*steps, op], [case]
        if site["span"] != site["callsite"]:
            return
        x, y = site["span"]
        if f[0] <= x < y <= f[1]:
            if seen:
                case = decision(b, e["at"][0], e["successor"][0])[0]
                return "let-else cleanup", steps, [case]
            return
        if ((x, y) != (f[1], f[7]) or bb["end"] == list(point) and (bb.get("switch") or bb.get("callee"))
                or any(b.events[u]["k"] not in {"DropSite", "RuntimeDrop", "ScopeEnd"}
                       for u in b.at[loc(point)])):
            return
        seen.add(point)
        nxt = only(edges(b, list(point)))
        if not nxt:
            return
        before, point = point, nxt


def discriminated(b, test):
    """Back the tested enum with a resolved input, address or normal call."""
    e = b.events[test]
    p = e["input"]
    l = p["local"]
    ty = b.v[l]["ty"]
    span = b.site(test)["span"]
    if p["projection"] == ["deref"] and b.v[l]["ref"] and ty.startswith("&"):
        ty = ty.removeprefix("&").removeprefix("mut ")
    elif p["projection"]:
        return
    labels = [(v["index"], v["name"], v["tag"], v["arity"]) for v in e["variants"]]
    if (not labels or len(set(v[1] for v in labels)) != len(labels)
            or len(set(v[2] for v in labels)) != len(labels)
            or [v[0] for v in labels] != list(range(len(labels)))):
        return
    if ty.startswith("std::option::Option<"):
        if labels != [(0, "None", "0", 0), (1, "Some", "1", 1)]:
            return
    elif not b.v[l]["arg"] or p["projection"] or ty.startswith("&"):
        return
    if b.root(l):
        if resolved_use(b, l, span, True):
            return []
        return
    a = only(b.defs[l])
    if a is None or not b.scratch(l) or not b.reaches(a, test) or b.site(a)["span"] != span:
        return
    w = b.events[a]
    if w["place"]["projection"] or erased(w["type"]) != b.v[l]["ty"]:
        return
    if w["k"] == "CallResult" and not p["projection"]:
        c = call(b, a)
        if (c and c.result == a and c.written and c.written[:2] == tuple(span)
                and c.block.get("call_source") == "Normal" and c.target() in c.names()):
            return [a]
    elif w["op"] == "Ref" and p["projection"] == ["deref"]:
        i = issued(b, a)
        if i is not None and only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == tuple(span)):
            q = b.events[i]
            root = q["place"]["local"]
            token = only(h for h in b.d.hir["use"] if h[4] == b.owner and span[0] < h[0] < h[1] <= span[1])
            if (token and not q["place"]["projection"] and ty == b.v[root]["ty"]
                    and resolved_use(b, root, list(token[:2]), True)):
                return [i, a]


def qualified(b, n, case):
    gate = decision(b, *case[2:4])
    if not gate or gate[0] != case:
        return
    read, j = gate[1]
    if case[0] == "variant":
        via = discriminated(b, j)
        if via is None:
            return
    elif case[0] == "bool":
        source = using(b, j)
        if source is None:
            return
        q = b.events[source]
        p = q["place"]
        if (p["projection"] or q["type"] != "bool" or q["k"] != "Copy" or not q["copy_type"]
                or not resolved_use(b, p["local"], b.site(j)["span"], True)):
            return
        via = [source]
    else:
        return
    if any(b.site(u)["macros"] or b.site(u)["callsite"] != b.site(u)["span"] for u in gate[1]):
        return
    return [read, j, *via]


def comparison(b, n, j):
    """The written binary comparison consumes the left call result."""
    x, y = b.site(j)["span"]
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[:2] == (x, y) and h[-1] == "binary")
    symbols = {"Gt": ">", "Lt": "<", "Ge": ">=", "Le": "<=", "Eq": "==", "Ne": "!="}
    w = b.events[j]
    use = only(b.peers(w["at"], READS))
    if (not op or not x <= op[6] < op[7] < op[10] < op[11] <= y or use is None
            or symbols.get(w.get("operator")) != b.d.source[op[7]:op[10]].decode().strip()
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == op[10:12])):
        return
    arg = b.events[use]
    writer = b.definition(use)
    if (arg["op"] != "Operator" or arg["ordinal"] or not arg["copy_type"] or arg["place"]["projection"]
            or writer is None or b.events[writer]["k"] != "CallResult" or arg["type"] != b.events[writer]["type"]
            or b.site(use) != b.site(n) or (c := call(b, writer)) is None or c.result != writer
            or not c.written or c.written[:2] != op[6:8] or c.block.get("call_source") != "Normal"
            or c.target() not in c.names()):
        return
    return [writer, use]


def later(b, n, leg, lane, pattern, case, past):
    e = b.events[n]
    x, y = b.site(n)["span"]
    if not past:
        got = extraction(b, n, pattern, case)
        if got and e["successor"] == [e["at"][0], e["at"][1] + 1]:
            return "pattern transfer", got
        return
    if leg[-1] == "match":
        if not only(g for g in b.d.hir["guard"] if g[4] == b.owner and f"{g[5]}.{g[6]}" == lane
                    and g[7:9] == leg[8:10] and g[0] <= x < y <= g[1]):
            return
    if switch(b, n):
        k, z = e["at"][0], e["successor"][0]
        taken = decision(b, k, z)
        if (not taken or taken[0][0] != "bool" or e["successor"][1]
                or b.blocks[k]["targets"] != b.blocks[k]["checked_targets"]
                or len(b.blocks[k]["targets"]) != 2):
            return
        read, test = taken[1]
        w = b.events[test]
        if (b.site(read) == b.site(n) and b.site(test) == b.site(n) and w["op"] == "Operator"
                and w["type"] == "bool" and (inputs := comparison(b, n, test))
                and not fixed_input(b, read, b.blocks[k]["tested"])):
            return "later test edge", [read, test, *inputs]
        return
    c = call(b, n)
    if (c and c.written and c.written[:2] == (x, y) and c.site == b.site(n)
            and c.block.get("call_source") == "Normal" and c.block["end"] == e["at"]
            and c.target() in c.names() and c.block["callee"] == b.events[c.result]["callee"]
            and b.events[c.result]["successor"] == e["successor"]
            and edges(b, e["at"]) == [tuple(e["successor"])]):
        return "guard call" if leg[-1] == "match" else "later test call", [c.result]


def position(b, n, m):
    e = b.events[n]
    lanes = m.lane.split("/")
    leg = b.d.legs.get((b.owner, lanes[-1]))
    if not leg:
        return failure(b, n, m, lanes)
    if (leg[-1] not in ("if", "match") or leg[-1] == "if" and not lanes[-1].endswith(".0")
            or not surrounds(b, lanes[:-1], leg[4:6])):
        return
    cs = list(outcomes(b, e["at"][0]))
    found = []
    route = []
    for case in cs:
        proof = qualified(b, n, case)
        if not proof:
            return
        route.extend(proof)
        if case[0] == "variant" and (slot := from_test(b, n, leg, *proof[:2])):
            found.append((slot[0], case, slot[1]))
    matched = only(found)
    if matched and (how := later(b, n, leg, lanes[-1], *matched)):
        if switch(b, n):
            cs.append(decision(b, e["at"][0], e["successor"][0])[0])
        return how[0], [*route, *how[1]], cs


def heading(b, cases, prefix):
    if len(cases) == 1 and cases[0][0] == "variant":
        tag = cases[0][1]
        if prefix in (f"In the {tag} arm, ", f"When Rust matches {tag}, "):
            return True
    if prefix.startswith("When ") and prefix.endswith(", "):
        terms = prefix[5:-2].split(" and ")
        return len(terms) == len(cases) and joint(b, cases, terms)
    return False


def guard_start(b, i, n, t, prefix, src):
    """A written mutable address reborrowed into the same guard call.

    One guard on two alternatives can lower to two calls on one row.
    Separate those evaluations by their proven variant, in both styles.
    """
    q = b.events[i]
    p = q["place"]
    m = t.m
    k, step = q["at"]
    if (q["k"] != "Borrow" or q["kind"] != "Mut { kind: Default }" or p["projection"]
            or k != b.events[n]["at"][0] or written_row(b, i) != m.line or not explicit(b, i, m)
            or not unique_path(b, i, m, prefix)
            or not only(h for h in b.d.hir["editable"] if h[:2] == (m.binding.start, m.binding.stop) and h[-1])):
        return
    through = dict(local=q["store"]["local"], projection=["deref"])
    r = only(b.peers([k, step + 1], "Reservation", through))
    if (r is None or b.site(r) != b.site(i) or not (second := reservation(b, r))
            or second.invoke.result != call(b, n).result
            or not b.reaches(reference(b, i), r)
            or b.v[through["local"]]["ty"] != b.v[b.events[r]["store"]["local"]]["ty"]):
        return
    if any(j != i and b.events[j]["place"] == p and b.events[j]["kind"] == q["kind"]
           and written_row(b, j) == m.line and outcomes(b, b.events[j]["at"][0]) == outcomes(b, k)
           for j in b.kind["Borrow"]):
        return
    why = "requires mut on " + src
    long = quote("the mutable borrow of " + src + " starts here (" + why + ").")
    short = quote(src + " borrowed (mutable, " + why + ").")
    start = t.match(long, short, context=lambda mark, seq, a, width: seq[a][0] == prefix)
    if start and unique(t, start):
        return start, second.cuts()


def receipts(b, i, n, suffix):
    e = b.events[n]
    kind = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    for t in b.participants[e["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or not m.lane or m.line != m.end or m.line != written_row(b, n)
                or m.endpoints != (m.handle, None) or b.d.stroke_lanes.get(m.id) != m.lane
                or on_site(b, n, m) or not (source := denotation(b, i, m))
                or not (where := position(b, n, m))):
            continue
        mode, steps, cases = where
        # Scratch Ref issues inside an ordinary binding and immediate
        # failure edges already have dedicated proofs.
        if mode == "let-else cleanup":
            if b.events[i]["k"] == "Borrow" and "ends_slot" in b.sites[loc(e["successor"])]:
                continue
        elif not suffix and mode in ("pattern transfer", "later test call") and b.events[i]["k"] == "Borrow":
            continue
        stem = "[Tt]he " + quote(kind + " borrow of " + source + suffix + " ends")
        for full, brief in ([("here", "")] if switch(b, n) else end_phrases(b, n)):
            hit = t.match(stem + quote(" " + full + "."), stem + quote(brief + "."), context=at_edge(b, n))
            if hit and unique(t, hit):
                prefix = t.words[0][hit[1][0]][0]
                if heading(b, cases, prefix) and distinct(b, i, n, m, prefix, suffix):
                    if mode == "guard call" and not suffix:
                        pair = guard_start(b, i, n, t, prefix, source)
                        if (pair and not b.reasons[i]
                                and all(start[0] + 1 == end[0] for start, end in zip(pair[0][1:], hit[1:], strict=True))):
                            yield [i, n], [pair[0], hit], "mutable loan through a guard call", [*steps, *pair[1]]
                    else:
                        yield [n], [hit], "loan ends at a " + mode, steps


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or e["loan"] is None or e.get("imaginary")
                or b.site(n)["macros"] or b.site(n)["lowering"] or not b.root(e["place"]["local"])
                or b.site(n)["span"] != b.site(n)["callsite"]):
            continue
        i = only(j for k in LEND for j in b.kind[k] if b.events[j]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or not continuous(b, i, n)
                or (suffix := holder(b, i, via[1])) is None or suffix not in names(b, i, n)):
            continue
        candidate = only(receipts(b, i, n, suffix))
        if candidate:
            indices, hits, mode, steps = candidate
            b.record(indices, hits, mode, via=list(dict.fromkeys(j for j in [*via, *steps] if j not in indices)))
