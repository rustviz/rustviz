"""An inner store displayed at a captured binding's outer column.

Resolve the destination twice, from the operand building the closure
and from the debug projection of its receiver. In particular, a borrow
of *p and a borrow of p occupy different places in the environment.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issue_store
from rv3_captures import inside
from rv3_contact import access_name, field_at
from rv3_inventory import region_points
from rv3_link_captured import capture, construction
from rv3_link_updates import dot, update
from rv3_observe import only, quote
from rv3_transfers import noncopy
from rv3_writes import written


def destination(b, i):
    w = b.events[i]
    s = b.site(i)
    op = written(b, i)
    if (w["place"]["local"] != 1 or w["op"] != "Use" or w["successor"] is not None
            or w["repr"]["glue"] or w["unsize_slice"] or not op or op[2] != op[3]
            or s["macros"] or not s["callsite"] == s["span"] == list(op[:2])):
        return
    if op[-1] == "update":
        proved = update(b, i)
        if proved:
            return proved[:2]
        return
    refs = list(b.peers(w["at"], "ReferentWrite"))
    if b.v[1]["ref"]:
        if (len(refs) != 1 or b.events[refs[0]]["place"] != w["place"]
                or b.events[refs[0]]["successor"] is not None or b.site(refs[0]) != s):
            return
    elif refs:
        return
    return op, [i, *refs]


def origin(a, ctor, n, key, debug, borrowed):
    arg = a.events[n]
    if not borrowed:
        if capture(a, ctor, n, (key, debug["place"], False), creation=True):
            return n, [], a.v[key.local]["ty"]
        return
    j = a.definition(n)
    if (not noncopy(arg) or j is None or sole(a, j) != n or a.events[j]["type"] != arg["type"]
            or a.site(j)["span"] != a.site(ctor)["span"]):
        return
    k = only(a.peers(a.events[j]["at"], "Borrow"))
    if k is None:
        return
    q, slot = a.events[k], a.v[arg["place"]["local"]]
    points = region_points(a.raw["indexed"].get(str(q["region"]), ""))
    if (q["place"]["local"] != key.local or q["loan"] is None or issue_store(a, k) != j
            or q["kind"] not in ("Mut { kind: ClosureCapture }", "Mut { kind: Default }")
            or not slot["ref"] or slot["immutable_ref"] or slot["ty"] != erased(arg["type"])
            or not slot["ty"].startswith("&mut ") or tuple(q["at"]) not in points
            or tuple(a.events[ctor]["at"]) not in points):
        return
    path = q["place"]["projection"]
    v = a.v[key.local]
    ty = v["ty"]
    if path[:1] == ["deref"]:
        if not v["ref"] or v["immutable_ref"] or not ty.startswith("&mut "):
            return
        ty, path = ty[5:], path[1:]
    if path:
        if (len(path) != 1 or not isinstance(path[0], dict) or "field" not in path[0]
                or not only(q["fields"])):
            return
        if a.d.members[key] and field_at(a.d.members[key], (path[0]["field"],)) != q["fields"][0]:
            return
    elif ty != slot["ty"][5:] or q["fields"]:
        return
    return k, q["fields"], slot["ty"][5:]


def resolve(b, i, op, built):
    a, ctor, operands = built
    w, recv = b.events[i], b.v[1]
    path = w["place"]["projection"]
    start = ["deref"] if recv["ref"] else []
    pos = len(start)
    if len(path) <= pos or path[:pos] != start or not isinstance(path[pos], dict):
        return
    n = operands.get(path[pos].get("field"))
    if n is None:
        return
    base = path[:pos+1]
    debug = only(x for x in recv.get("names", ()) if x["place"]["local"] == 1
                 and x["place"]["projection"] in (base, base + ["deref"]))
    if not debug or debug["source"]["span"] != debug["source"]["callsite"]:
        return
    prefix = debug["place"]["projection"]
    borrowed = prefix != base
    key = b.d.by_definition.get((a.body, *debug["source"]["callsite"]))
    if not key or path[:len(prefix)] != prefix or a.root(key.local) != key.name:
        return
    from_outer = origin(a, ctor, n, key, debug, borrowed)
    if not from_outer:
        return
    k, fields, ty = from_outer
    if debug["name"] != "__".join([key.name, *fields]):
        return
    suffix = path[len(prefix):]
    member = None
    if len(suffix) == 2 and isinstance(suffix[0], dict) and not fields and borrowed:
        member = field_at(a.d.members[key], (suffix[0].get("field"),))
        if not member or suffix[1] != "deref" or w["fields"] != [None, member]:
            return
    elif (suffix not in ([], ["deref"]) or w["fields"] != [None]
          or ty != ("&mut " if suffix else "") + erased(w["type"])):
        return
    p = a.events[k]["place"]["projection"]
    star = bool(suffix) or p == ["deref"]
    names = [key.name, *fields] + ([member] if member else [])
    lhs = ("*" if star else "") + ".".join(names)
    lo, hi = op[6:8]
    root = lo + int(star)
    end = root + len(key.name.encode())
    if (b.d.source[lo:hi].decode() != lhs or not only(
            r for r in b.d.hir["use"] if r[:2] == (root, end) and r[4] == a.body
            and r[5:7] == (key.start, key.stop) and r[-1] == key.name)):
        return
    if len(names) > 1 and not only(
            r for r in b.d.hir["field"] if r[:2] == (root, hi) and r[4] == a.body
            and r[6:8] == (root, end) and r[-1] == names[-1]):
        return
    # The resolved base carries both identifiers, including when the
    # displayed field has its own column under that base.
    if not only(h for h, bind in b.d.chosen.items() if bind == key
                and b.d.columns.get(h) == key.name
                and {(key.start, key.stop), (root, end)} <= b.d.tokens.get(h, set())):
        return
    return key, k, borrowed, bool(suffix), member


def lead(t, expr, parent, ctor):
    """Other captions can precede the write on this precise dot.

    Reject competing predicates, changed scope cues and incomplete pairs.
    These clauses do not themselves establish a write or earn credit.
    """
    a, z = (s[:-1] for s in t.words)
    if not a and not z:
        return True
    cue = "Inside the closure, "
    if a == [(cue, f"this copies the captured {expr}.")]:
        return z == [(cue, f"copy from the captured {expr}.")]
    if expr.startswith("*"):
        p = expr[1:]
        return (a == [("", f"This is the last direct use of the reference in {p}.")]
                and z == [("", f"Last direct use of {p}.")]
                or a == [("", f"This is the last direct use of the caller’s reference in {p}.")]
                and z == [("", f"Last direct use of parameter {p}.")])
    import re
    start = f"The closure borrows {expr} mutably and is passed to "
    tail = f" (requires mut on {expr})."
    if not a or a[0][0] or not (match := re.fullmatch(quote(start) + r"(\w+)" + quote(tail), a[0][1])):
        return False
    fn = match[1]
    from rv3_calls import call
    sent = sole(parent, ctor)
    if sent is None:
        return False
    e = parent.events[sent]
    slot = e.get("ordinal")
    result = only(parent.peers(e["at"], "CallResult"))
    c = call(parent, result) if result is not None else None
    if (e["k"] != "Move" or e["op"] != "Call" or not e["move_out"] or not c
            or c.target() != fn or c.function != fn or not c.block["real"] or not c.block["checked"]
            or c.block["cleanup"] or c.args.get(slot) != sent or not c.written_position(slot)
            or c.block["arguments"][slot - 1] != parent.site(ctor)
            or e["place"] != parent.events[ctor]["place"] or parent.definition(sent) != ctor):
        return False
    first = f"{fn} receives a closure that borrows {expr} mutably{tail}"
    return (z[:1] == [("", first)] and (not a[1:] and not z[1:]
            or a[1:] == [("", f"The mutable borrow of {expr} ends when {fn} returns.")]
            and z[1:] == [("", f"The mutable borrow of {expr} ends on return from {fn}.")]))


def replaced(b, i, t, key, built):
    """The adjacent destruction is a distinct event. Recover its normal store."""
    from rv3_link_captured import environment
    from rv3_link_o_capturereplace import pointee, readings, replacement
    from rv3_link_o_captureremnants import creator, normal
    if not creator(b, built) or len(built[2]) != 1 or not (f := only(environment(b))) or f.binding != key:
        return
    # Reconstruct on an empty reader. Previously accepted DropSite
    # claims may already exist when the placement is inspected again.
    from rv3_observe import Body
    fresh = Body(b.d, b.raw, b.target)
    death = only(k for k in fresh.kind["DropSite"] if fresh.events[k]["normal"] == b.events[i]["at"])
    runtime = normal(fresh, death) if death is not None else None
    if runtime is None or not pointee(fresh, f, death, runtime):
        return
    chain = replacement(fresh, death, f)
    if (not chain or chain[2] != i
            or only(readings(fresh, death, runtime, f, chain)) != (t.target, [0, 1], [0, 1])):
        return
    return key.name, [death, runtime, *chain[:2]]


def live_capture(a, ctor, operands, key, path):
    """The same mutable loan must cover the entire construction."""
    if len(path) < 2 or path[0] != "deref" or not isinstance(path[1], dict):
        return False
    sent = operands.get(path[1].get("field"))
    held = a.definition(sent) if sent is not None else None
    if held is None or sole(a, held) != sent:
        return False
    at = a.events[held]["at"]
    i = only(a.peers(at, "Borrow"))
    if i is None or issue_store(a, i) != held:
        return False
    q = a.events[i]
    end = a.events[ctor]["at"]
    if (q["loan"] is None or q["place"]["local"] != key.local or q["kind"] == "Shared"
            or at[0] != end[0] or at[1] >= end[1]):
        return False
    points = set(region_points(a.raw["indexed"].get(str(q["region"]), "")))
    return all((at[0], k) in points for k in range(at[1], end[1]+1))


def direct(b, i, t, key):
    """A sentence naming FnMut designates one direct closure body.

    The queried binding is external. Rebuild the exact field and its
    originating mutable borrow as well as the inner place being written.
    """
    from rv3_paths import check_path, outcomes
    if (not key or b.raw["kind"] != "Closure" or b.v[1]["immutable_ref"] or not b.v[1]["ref"]
            or not t.words[0] or len(t.words[0]) != len(t.words[1])):
        return
    w, m = b.events[i], t.m
    # In a replacement, the destruction comes first. Its own reader
    # validates the complete pair, including any construction receipt.
    pos = 1 if w["k"] == "Assignment" and w["repr"]["glue"] else len(t.words[0])-1
    if pos >= len(t.words[0]) or not t.words[0][pos][1].startswith("The FnMut closure writes to "):
        return
    if (w["k"] != "Assignment" or w["place"]["local"] != 1 or w["successor"] is not None
            or w["unsize_slice"] or w["op"] != "Use" or m.binding != key or not m.hit
            or m.lane or b.d.stroke_lanes.get(m.id) or not b.d.on_branch(m) or not dot(b, i, m)
            or b.d.chosen.get(m.handle) != key or b.d.columns.get(m.handle) != m.column
            or len(m.symbols) != 2 or m.symbols[1] or b.d.symbol_handles.get(m.symbols[0]) != m.handle
            or b.rows[i]["lane"] != "normal" or outcomes(b, w["at"][0]) or not check_path(b, i, m, "")):
        return
    r = only(b.peers(w["at"], "ReferentWrite"))
    if (r is None or b.events[r]["place"] != w["place"] or b.events[r]["successor"] is not None
            or b.site(r) != b.site(i) or only(b.peers(w["at"], "Assignment")) != i):
        return
    built = construction(b)
    if not built:
        return
    a, ctor, args = built
    x, z = b.site(i)["span"]
    body = only(h for h in b.d.hir["closure"] if h[0] <= x < z <= h[1])
    inner = only(h for h in b.d.hir["body"] if h[4] == b.body)
    outer = only(h for h in b.d.hir["body"] if h[4] == a.body)
    sig = b.raw["source"]
    if (a.raw["kind"] not in ("Fn", "AssocFn") or a.body != b.owner or key.body != a.body
            or not body or list(body[:2]) != b.v[1]["source"]["span"]
            or not live_capture(a, ctor, args, key, w["place"]["projection"])
            or not inner or not outer or not outer[0] <= body[0] < body[1] <= outer[1]
            or not sig["span"][1] <= inner[0] <= x < z <= inner[1] <= body[1]
            or b.v[1]["source"] != a.site(ctor) or sig["macros"] or sig["lowering"]
            or sig["span"] != sig["callsite"] or b.site(i)["macros"] or b.site(i)["lowering"]
            or b.site(i)["span"] != b.site(i)["callsite"]
            or any(not block["real"] or not block["checked"] or block["cleanup"]
                   for block in (a.blocks[a.events[ctor]["at"][0]], b.blocks[w["at"][0]]))):
        return
    if w["repr"]["glue"]:
        chain = replaced(b, i, t, key, built)
        if not chain:
            return
        expr, via = chain
    else:
        pair = destination(b, i)
        proof = pair and resolve(b, i, pair[0], built)
        if not proof or proof[0] != key or not proof[2] or proof[3]:
            return
        expr = access_name(a, proof[1], m)
        if not expr or not lead(t, expr, a, ctor):
            return
        via = pair[1][1:-1]
    op = only(h for h in b.d.hir["operation"] if h[4] == a.body and h[-1] in ("assign", "update")
              and h[2] == m.line and b.d.source[slice(*h[6:8])].decode() == expr)
    if (not op or op != written(b, i) or expr.lstrip("*") != m.column
            or t.words[0][pos] != ("", f"The FnMut closure writes to {expr} through its captured mutable reference.")
            or t.words[1][pos] != ("", f"{expr} written through the FnMut closure’s mutable capture.")):
        return
    return (i, r), (t.target, [pos, 1], [pos, 1]), via, expr


def placed(b, indices, citations, via, key):
    if len(indices) != 2 or len(citations) != 1 or citations[0][0] not in b.by_target:
        return False
    i = only(j for j in indices if b.events[j]["k"] == "Assignment")
    proof = i is not None and direct(b, i, b.by_target[citations[0][0]], key)
    return bool(proof and set(indices) == set(proof[0]) and citations[0] == proof[1] and via == proof[2])


def capture_writes(b):
    if b.raw["kind"] != "Closure" or b.v[1]["immutable_ref"]:
        return
    writes = [(i, dest) for i in b.kind["Assignment"] if (dest := destination(b, i))]
    if not writes or not (built := construction(b)):
        return
    for i, (op, ids) in writes:
        proof = resolve(b, i, op, built)
        if not proof:
            continue
        key, k, borrowed, behind, member = proof
        for t in b.target:
            m = t.m
            if (m.binding != key or m.lane or b.d.chosen.get(m.handle) != key
                    or not dot(b, i, m)):
                continue
            expr = access_name(built[0], k, m)
            if not expr or expr.lstrip("*") != m.column:
                continue
            if b.v[1]["ref"] and borrowed and not behind:
                explain = f"the FnMut closure writes to {expr} through its captured mutable reference."
                brief = f"{expr} is written through the FnMut closure’s mutable capture."
            else:
                what = "the captured " + expr
                if member:
                    what = f"field {member} of {what}"
                if behind:
                    what = "the value behind " + what
                explain = f"this assignment writes a new value to {what}."
                brief = f"{what} is written here."
            hit = t.match(quote(explain), quote(brief), context=inside)
            if not hit and (receipt := direct(b, i, t, key)):
                hit = receipt[1]
            if hit:
                if op[-1] == "update":
                    store, operand, *refs = ids
                    b.record([store, *refs], [hit], "write through closure field", capture=key, via=[operand])
                else:
                    b.record(ids, [hit], "write through closure field", capture=key)
