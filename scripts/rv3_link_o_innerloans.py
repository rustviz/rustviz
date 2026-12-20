"""A closure borrows its captured variable or one disjoint captured member.

The name is from the constructor, the Ref and its lifetime from the
closure. Reconcile those places through the actual environment operand
before reading the explicitly qualified sentences on the creator's dot.
"""
from rv3_arguments import operator
from rv3_borrows import edge_matches, formatting_macro, issued, issue_store, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_captures import inside
from rv3_contact import column, field_at, resolved_use
from rv3_inventory import region_points
from rv3_link_call_ends import continuous, formatting_input, move
from rv3_link_capture_methods import placed, projected
from rv3_link_capture_writes import origin
from rv3_link_captured import Field, capture, construction
from rv3_link_o_projections import binding
from rv3_observe import LEND, only, quote
from rv3_paths import outcomes, written_row


def slot(b, built, i):
    """Resolve the entire debug place, including the last dereference.

    An environment holding a unique reference to a reference slot can
    lend that slot inside the closure. It is distinct from lending the
    value behind the original reference.
    """
    a, ctor, operands = built
    q = b.events[i]
    p = q["place"]
    base = ["deref"] if b.v[1]["ref"] else []
    path = p["projection"]
    pos = len(base)
    if (p["local"] != 1 or q["fields"] != [None] or len(path) <= pos
            or not isinstance(path[pos], dict) or set(path[pos]) != {"field"}):
        return
    idx = path[pos]["field"]
    base.append(path[pos])
    op = operands.get(idx)
    if (op is None or path not in (base, base + ["deref"]) or a.events[op]["ordinal"] != idx
            or a.site(op) != a.site(ctor) or not a.blocks[a.events[ctor]["at"][0]]["real"]):
        return
    debug = only(d for d in b.v[1].get("names", ()) if d["place"]["local"] == 1
                 and d["place"]["projection"] in (base, base + ["deref"]))
    if (not debug or debug["place"] != p or debug["source"]["macros"]
            or debug["source"]["callsite"] != debug["source"]["span"]):
        return
    key = b.d.by_definition.get((a.body, *debug["source"]["span"]))
    if not key or not binding(a, key, key.local):
        return
    borrowed = path != base
    if debug["name"] == key.name:
        f = capture(a, ctor, op, (key, p, borrowed), creation=True)
        if f and not f.through:
            return f, None
        return
    # A debug label such as p__s is corroboration, never the source
    # of the member. Derive its ordinal and name from the outer MIR.
    value = projected(a, ctor, op, key, debug, borrowed)
    if value:
        return value
    data = origin(a, ctor, op, key, debug, borrowed)
    if not data or not borrowed:
        return
    k, fields, ty = data
    path = a.events[k]["place"]["projection"]
    if (len(fields) == 1 and len(path) == 1 and isinstance(path[0], dict)
            and field_at(a.d.members[key], (path[0].get("field"),)) == fields[0]
            and debug["name"] == key.name + "__" + fields[0]):
        return Field(a, ctor, op, key, p, True, False, False, ty), fields[0]


def source(b, i, f, part):
    a, key = f.parent, f.binding
    site = b.site(i)
    x, z = site["span"]
    creator = a.site(f.creation)
    span = tuple(creator["span"])
    row = written_row(b, i)
    if (creator["span"] != creator["callsite"] or not span[0] < x < z <= span[1]
            or only(h[:2] for h in b.d.hir["closure"] if h[0] < x < z <= h[1]) != span
            or only(j for j in b.users[1] if b.events[j]["k"] in LEND
                    and b.events[j]["place"] == f.place and written_row(b, j) == row) != i):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == a.body and x <= h[0] < h[1] <= z)
    if (not use or use[2:4] != (row, row) or use[5:7] != (key.start, key.stop)
            or use[-1] != key.name or not resolved_use(a, key.local, list(use[:2]), True)):
        return
    if any(u[4:7] == use[4:7] and u[2] == row and not span[0] < u[0] < u[1] <= span[1]
           and any(h[0] < u[0] < u[1] <= h[1] for h in b.d.hir["closure"]) for u in b.d.hir["use"]):
        return
    label = key.name
    if part:
        if not only(h for h in b.d.hir["field"] if h[4] == a.body and h[:2] == (use[0], z)
                    and h[6:8] == use[:2] and h[-1] == part):
            return
        label += "." + part
    if b.d.source[use[0]:z].decode() != label:
        return
    root = only(h for h, k in b.d.chosen.items() if k == key and b.d.columns.get(h) == key.name
                and (key.start, key.stop) in b.d.tokens[h])
    if not root or any(h != root for h in b.d.tokens if use[:2] in b.d.tokens[h]):
        return
    # The code panel may omit highlighting a use (e.g. in a format
    # string). In every case the declaration itself has to be linked.
    return label, use, root


def inner_ref(b, i, f):
    q = b.events[i]
    w = issue_store(b, i)
    shared = q["kind"] == "Shared"
    l = q["store"]["local"]
    if (w is None or issued(b, w) != i or b.site(w) != b.site(i) or only(b.peers(q["at"], LEND)) != i
            or q["store"]["projection"] or not l or only(b.defs[l]) != w
            or b.v[l]["ty"] != ("&" if shared else "&mut ") + f.ty
            or b.events[w]["successor"] is not None
            or not shared and (b.v[1]["immutable_ref"] or f.by_ref and f.immutable)):
        return
    if q["loan"] is None:
        if (not shared or not (b.v[1]["immutable_ref"] or f.by_ref and f.immutable)
                or any(entry["at"] == q["at"] for entry in b.raw["loans"])):
            return
        table = b.raw["inferred"]
    else:
        if b.raw["loans"][q["loan"]].get("activate"):
            return
        table = b.raw["indexed"]
    if tuple(q["at"]) in region_points(table.get(str(q["region"]), "")):
        return w


def receipt(b, i, w, use, actor):
    """The store initializes one written binding, optionally unused."""
    q = b.events[i]
    l = q["store"]["local"]
    v = b.v[l]
    site = b.site(i)
    x, z = site["span"]
    row = written_row(b, i)
    if (not v["user"] or v["arg"] or not v.get("pattern") or b.events[w]["auto_ref"]
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or not x < use[0] or not only(h for h in b.d.hir["address"]
                                          if h[:5] == (x, z, row, row, b.owner))):
        return
    pair = tuple(v["pattern"]["span"])
    key = b.d.by_definition.get((b.body, *pair))
    shared = q["kind"] == "Shared"
    decl = binding(b, key, l)
    if (not decl or decl[-1] != ("ref" if shared else "mutref") or key.line != row
            or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                        and h[:2] == (x, z) and h[10:12] == pair)
            or b.d.source[x:use[0]] != (b"&" if shared else b"&mut ")):
        return
    mode, article = ("immutable", "an") if shared else ("mutable", "a")
    ex = [f"{key.name} receives {article} {mode} reference to {actor}."]
    br = [f"{actor} borrowed for {key.name} ({mode})."]
    n = only(j for j in b.kind["LoanEnd"] if edge_matches(b, i, j))
    if n is not None and not b.rows[n]["rule"]:
        cut = b.events[n]
        if (cut["at"] == [q["at"][0], q["at"][1] + 1]
                and cut["successor"] == [q["at"][0], q["at"][1] + 2]
                and b.site(n).get("bound") == q["store"] and b.site(n)["span"] == list(pair)
                and b.site(n)["callsite"] == list(pair) and not b.site(n)["macros"]
                and continuous(b, i, n)):
            end = f"the {mode} borrow of {actor} created for {key.name} ends"
            return [*ex, end + " here."], [*br, end + "."], [w], n
    return ex, br, [w], None


def operand(b, i, w, use, actor):
    """Follow an automatic borrow to the exact call that consumes it."""
    q = b.events[i]
    site = b.site(i)
    n = only(j for j in b.kind["LoanEnd"] if edge_matches(b, i, j))
    if (n is None or q["kind"] != "Shared" or not b.scratch(q["store"]["local"])
            or use[0] != site["span"][0] or not continuous(b, i, n)):
        return
    c = call(b, n)
    cut = b.events[n]
    if (not c or c.block["end"] != cut["at"] or b.events[c.result]["successor"] != cut["successor"]
            or not c.block["checked"] or cut["successor"] not in c.block["checked_targets"]
            or edges(b, cut["at"]) != [tuple(cut["successor"])]
            or outcomes(b, cut["at"][0])):
        return
    stem = "the immutable borrow of " + actor + " ends"
    mac = formatting_macro(b, i)
    if mac:
        pack = formatting_input(b, i, w, c)
        lo, hi = mac[2]
        if (not pack or macro_call(b, n) != mac or not lo < site["span"][0] < site["span"][1] < hi
                or not b.events[w]["auto_ref"] and not only(
                    u for u in b.d.hir["literal"] if u[4] == b.owner and u[:2] == (lo, hi))
                or b.events[c.result]["callee"] != c.block["callee"]):
            return
        name = mac[1] + "!"
        head = f"{name} borrows {actor} immutably"
        ex = [head + " for formatting.", f"{stem} when the call in {name} returns."]
        br = [head + ".", f"{stem} on return in {name}."]
        return ex, br, [w, *pack[1], c.result], n
    fn = c.function
    m = move(b, w, "Call")
    if (m is None or not b.events[w]["auto_ref"] or site["macros"] or site["lowering"]
            or site["span"] != site["callsite"]
            or c.site["macros"] or c.site["span"] != c.site["callsite"]
            or operator(b, c) not in ("==", "!=") or fn not in ("eq", "ne")
            or b.events[c.result]["callee"] != "std::cmp::PartialEq::" + fn
            or c.block["callee"] != b.events[c.result]["callee"] or b.events[c.result]["type"] != "bool"
            or c.args.get(2) != m or c.block["arguments"][1]["span"] != site["span"]):
        return
    expr = b.source(c.result)
    ex = [f"{fn} borrows {actor} immutably.", f"{stem} when the comparison {expr} finishes."]
    br = [f"immutable borrow of {actor} for {fn}.", f"{stem} after the comparison {expr}."]
    return ex, br, [w, m, c.result], n


def evidence(b, i, f, label, use, root, proof):
    ex, br, via, end = proof
    ids = [i, *via] + ([end] if end is not None else [])
    for t in f.parent.participants[f.binding.local]:
        m = t.m
        if (not m.hit or not placed(b, t, f, ids) or f.binding not in b.d.declared[m.handle]
                or column(f.parent, f.binding.local, m, field=True) != label
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
            continue
        # For a conditional capture the formatting target belongs
        # to the constructor's leg. Check both the physical stroke
        # and the switch reaching the outer constructor.
        mac = formatting_macro(b, i)
        if m.lane and mac and mac[1] == "println" and label == f.binding.name:
            parent = f.parent
            entry = parent.events[f.creation]["at"][0]
            case = only(outcomes(parent, entry))
            if (not case or b.d.stroke_lanes.get(m.id) != m.lane or not b.d.on_branch(m)):
                continue
            switch = parent.blocks[case[2]]
            if not switch["checked"] or [case[3], 0] not in switch["checked_targets"]:
                continue
        if label == f.binding.name:
            if m.handle != root:
                continue
        elif (use[1] + 1, b.site(i)["span"][1]) not in b.d.tokens[m.handle]:
            continue
        hit = t.match(list(map(quote, ex)), list(map(quote, br)), context=inside)
        if hit and all(seq.count(s) == 1 for seq, (start, width) in zip(t.words, hit[1:], strict=True)
                       for s in seq[start:start + width]):
            yield hit


def run(b):
    if b.raw["kind"] != "Closure" or b.raw["source"]["macros"] or not (built := construction(b)):
        return
    for i in b.kind["Borrow"]:
        k = b.events[i]["at"][0]
        if (b.rows[i]["rule"] or not b.blocks[k]["real"] or b.blocks[k]["cleanup"] or outcomes(b, k)
                or not (data := slot(b, built, i))):
            continue
        f, part = data
        src = source(b, i, f, part)
        w = inner_ref(b, i, f)
        if not src or w is None:
            continue
        named = b.v[b.events[i]["store"]["local"]]["user"]
        reader = receipt if named else operand
        proof = reader(b, i, w, src[1], "the captured " + src[0])
        if not proof or not (hit := only(evidence(b, i, f, *src, proof))):
            continue
        _, _, via, end = proof
        ids = [j for j in (i, end) if j is not None and not b.rows[j]["rule"] and not b.reasons[j]]
        if ids:
            related = [j for j in (i, end) if j is not None and j not in ids]
            why = "named reference to a capture" if named else "captured operand borrowed until call return"
            b.record(ids, [hit], why, capture=f.binding, via=[*via, *related])
