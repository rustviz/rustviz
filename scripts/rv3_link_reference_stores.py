"""A write through an existing mutable reference at its last direct use.

Resolve both sides of *p = &item, including the compiler's optional
reborrow. An arrow proves a specific delivery, but the write needs its
own sentence on p. The written place can involve a second dereference.
"""
from rv3_borrows import erased, issued
from rv3_contact import on_site
from rv3_link_branch_products import continues
from rv3_link_index_receivers import same_loan
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_referents import binding, pointee, value
from rv3_link_updates import dot, say
from rv3_members import delivery, source
from rv3_observe import only, quote
from rv3_writes import written


def store(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    name = b.root(l)
    if (not name or not v["ref"] or v["arg"] or v["guard_ref"] or v["copy_type"]
            or v["immutable_ref"] or p["projection"] not in (["deref"], ["deref", "deref"])
            or e["successor"] is not None or b.owner != b.body):
        return
    at = e["at"]
    i = only(b.peers(at, "Assignment", p))
    end = only(b.peers(at, "ReferenceLastUse", dict(local=l, projection=[])))
    a = only(j for j in b.defs[l] if not b.events[j]["place"]["projection"])
    if (None in (i, end, a) or only(b.peers(at, "ReferentWrite")) != n or b.events[end]["also_defines"]
            or not b.reaches(a, i) or b.events[a]["k"] not in ("Assignment", "CallResult")
            or b.events[a]["op"] not in ("Ref", "Use", "Call") or erased(b.events[a]["type"]) != v["ty"]):
        return
    op = written(b, i)
    w = b.events[i]
    ty = erased(w["type"])
    s = b.site(i)
    depth = len(p["projection"])
    # A direct local or field of one has a distinct receipt on its
    # referent. Keep those with the proof that requires that mark.
    if b.events[a]["op"] == "Ref":
        original = issued(b, a)
        if original is None or b.events[original]["kind"] != "Mut { kind: Default }":
            return
        parts = b.events[original]["place"]["projection"]
        if depth == 1 and not any(k == "deref" or isinstance(k, dict) and "index" in k for k in parts):
            return
    dest = "*" * depth + name
    if (not op or op[-1] != "assign" or op[2] != op[3] or s["span"] != list(op[:2])
            or not op[0] == op[6] < op[7] < op[10] < op[11] == op[1]
            or s["callsite"] != s["span"] or s["macros"] or s["lowering"]
            or b.site(n) != s or b.site(end) != s or b.d.source[op[6]:op[7]].decode() != dest
            or not ty.startswith("&") or ty.startswith("&mut ") or v["ty"] != "&mut " * depth + ty
            or w["op"] != "Use" or w["fields"] or w["unsize_slice"] or w["successor"] is not None
            or any(j != i and b.events[j]["place"] == p and b.site(j)["line"] == s["line"] for j in b.defs[l])):
        return
    rhs = value(b, i, op)
    if not rhs:
        return
    origin, sent = rhs
    src = pointee(b, i, op, *rhs)
    if (not src or b.site(sent) != s or b.events[sent]["ordinal"] != 0
            or b.d.source[op[10]:op[11]].decode() != "&" + src[0]):
        return
    site = source(b, i, sent, origin, edit=op)
    q = b.events[site.read]
    if (site.what != "immutable" or q["k"] != "Borrow" or q["kind"] != "Shared"
            or q["loan"] is None or not same_loan(b, q)
            or not all(b.site(j)["span"] == list(op[10:12]) and not b.site(j)["macros"]
                       for j in src[1][:-1])):
        return
    receipt = delivery(b, i, (), site)
    if not receipt or receipt[1] or len(receipt[0]) != 2:
        return
    return l, i, op, end, name, dest, src[0], receipt[0], [a, *src[1], i, end]


def witness(b, n, l, i, op, end, name, dest, src, receipts, via):
    arrow, put = receipts
    for t in b.participants[l]:
        m = t.m
        if (t.target != put[0] or not anchored(b, m) or not all(dot(b, j, m) for j in (i, end, n))
                or m.column != name or m.symbols[0].split("@")[0] != name or m.symbols[1]
                or b.d.chosen.get(m.handle) != m.binding or b.d.stroke_lanes.get(m.id, "") != m.lane):
            continue
        use = binding(b, l, op[6:8], m)
        if not use or use[:2] not in b.d.tokens[m.handle] or m.binding.name != name:
            continue
        edge = only(q for q in b.lines[m.line] if q.target == arrow[0])
        if (not edge or edge.m.role != "arrow" or edge.m.endpoints[1] != m.handle
                or edge.m.symbols[1] != m.symbols[0] or not on_site(b, i, edge.m)
                or edge.m.end != m.line or edge.m.lane != m.lane):
            continue
        handle = edge.m.endpoints[0]
        key = b.binding(edge.m, handle)
        if (not key or key.name != src or key.body != b.body or key.local != b.events[via[1]]["place"]["local"]
                or edge.m.symbols[0].split("@")[0] != src or b.d.chosen.get(handle) != key
                or not {(key.start, key.stop), (op[10]+1, op[11])} <= b.d.tokens[handle]
                or b.d.by_definition.get((key.body, key.start, key.stop)) != key):
            continue
        hit = say(b, n, t, "[Tt]" + quote(f"his assignment writes a new immutable reference to {dest}."),
                  quote(f"{dest} is written here."))
        cue = agreement(t, hit)
        last = t.match(quote(f"This is the last direct use of the current reference in {name}."),
                       quote(f"Last direct use of the current reference in {name}."))
        if (cue is None or agreement(edge, arrow) != cue
                or not continues(t, last, cue) or not continues(t, put, cue)
                or t.match(quote(f"{dest} receives an immutable reference to {src}."),
                           quote(f"Store an immutable reference to {src} in {dest}.")) != put
                or not all(last[k] == [hit[k][0]+1, 1] and put[k] == [hit[k][0]+2, 1] for k in (1, 2))):
            continue
        yield [hit, last, put, arrow]


def reference_stores(b):
    for n in b.kind["ReferentWrite"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        data = store(b, n)
        if data and (hits := only(witness(b, n, *data))):
            b.record([n], hits, "store a named immutable reference through a mutable one", via=data[-1])
