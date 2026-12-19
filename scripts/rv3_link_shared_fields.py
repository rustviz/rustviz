"""Initializer fields on a column reused by several declarations.

Use the code token on the parent header and the two linked header
identifiers. Check the HIR field and input, its MIR ordinal and the
actual incoming arrow, including the call token for a returned value.
This resolves placement only. Ordinary rules still need the text.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call, logo
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import initializer
from rv3_observe import Body, only
from rv3_receipts import inputs
from rv3_transfers import noncopy, using


def product(b, key, row):
    d = b.d
    decl = key.start, key.stop
    v = b.v[key.local]
    if (not v["user"] or v["guard_ref"] or not only(q for q in d.hir["definition"]
            if q[4] == b.body and q[:2] == decl and q[-1] == key.name)):
        return
    bound = only(q for q in d.hir["binding"] if q[:2] == decl and q[4:6] == (key.name, "value"))
    i = only(i for i in b.defs[key.local] if not b.events[i]["place"]["projection"]
             and b.site(i)["line"] == row)
    if not bound or i is None or b.owner != b.body:
        return
    h = initializer(b, i, key)
    w = b.events[i]
    s = w.get("aggregate")
    if (not h or not h[8] == h[9] == row or h[:2] != tuple(b.site(i)["span"])
            or not s or s["kind"] not in ("tuple", "struct") or w["fields"] or w["unsize_slice"]):
        return
    names = list(map(str, bound[6:]))
    fields = [q for q in d.hir["member"] if q[4] == b.body and q[:2] == decl]
    if (len(fields) != len(names) or len(names) != len(set(names)) or s["arity"] != len(names)
            or {q[5]: str(q[6]) for q in fields} != dict(enumerate(names))
            or any(d.members[key].get((idx,)) != name for idx, name in enumerate(names))):
        return
    if s["kind"] == "tuple":
        if names != list(map(str, range(s["arity"]))):
            return
    elif s["fields"] != names or s["name"] != s["adt"] or s["variant"]:
        return
    return i, names


def incoming(b, i, n, dest, tag, row):
    d = b.d
    span = member(b, i, n)
    start = b.definition(n)
    r = b.events[n]
    if (not span or start is None or sole(b, start) != n or b.site(n) != b.site(i)
            or r["k"] != "Move" or not r["move_out"] or r["fields"] or not path_to(b, start, n)
            or b.site(start)["macros"] or not list(span) == b.site(start)["span"] == b.site(start)["callsite"]):
        return False
    q = b.events[start]
    v = b.v[r["place"]["local"]]
    if (q["place"] != r["place"] or q["type"] != r["type"] or erased(q["type"]) != v["ty"]
            or r["copy_type"] != v["copy_type"]):
        return False
    edge = only(m for m in d.marks if m.role == "arrow" and m.line == row and m.endpoints[1] == dest)
    if (not edge or edge.end != row or edge.lane or not edge.hit or edge.symbols[1] != tag
            or not all(edge.words)):
        return False
    if q["k"] == "CallResult":
        c = call(b, start)
        if (not ordinary(b, c) or c.result != start or not noncopy(r) or edge.endpoints[0] is not None
                or edge.symbols[0] != c.target()):
            return False
        glyph = only(m for m in d.marks if m.role == "fn" and m.line == row and m.endpoints == edge.endpoints)
        return (glyph and glyph.hit and glyph.end == row and not glyph.lane and glyph.symbols == edge.symbols
                and logo(c, glyph))
    read = using(b, start)
    if read is None or not r["copy_type"] or b.site(read) != b.site(start):
        return False
    e = b.events[read]
    h = edge.endpoints[0]
    src = d.chosen.get(h)
    if (not src or src.body != b.body or e["k"] != "Copy" or not e["copy_type"] or e["move_out"]
            or e["place"] != dict(local=src.local, projection=[]) or e["type"] != r["type"]
            or not b.v[src.local]["copy_type"] or not {span, (src.start, src.stop)} <= d.tokens[h]
            or not only(u for u in d.hir["use"] if u[:2] == span and u[4:7] == (b.owner, src.start, src.stop)
                        and u[-1] == src.name)):
        return False
    header = only(node for node in d.panel.iter() if node.get("data-rv-kind") == "header"
                  and node.get("data-hash") == h and node.get("data-rv-var") == edge.symbols[0])
    return header is not None


def shared_fields(d, roots):
    if not roots:
        return {}
    by_handle, by_name = defaultdict(list), defaultdict(list)
    for node in d.panel.iter():
        if node.get("data-rv-kind") != "header":
            continue
        h = node.get("data-hash")
        tag = node.get("data-rv-var")
        if not h or not tag or node.get("data-rv-id") != "hdr:" + tag:
            continue
        by_handle[h].append(tag)
        by_name[tag].append(h)
    fields = {}
    bodies = {}
    for (h, line), key in roots.items():
        if (not key or not key.local or not d.members.get(key) or line != key.line or (key.start, key.stop) not in d.tokens[h]
                or d.columns.get(h) != key.name or h in d.chosen or len(d.declared[h]) < 2):
            continue
        tag = only(by_handle[h])
        if (not tag or "." in tag or tag.split("@")[0] != key.name or only(by_name[tag]) != h
                or any(q[2] <= line <= q[3] and q[-1] == key.name for q in d.hir["use"])):
            continue
        if key.body not in bodies:
            bodies[key.body] = Body(d, d.bodies[key.body], [])
        b = bodies[key.body]
        shape = product(b, key, line)
        if not shape:
            continue
        i, names = shape
        for idx, n in (inputs(b, i) or {}).items():
            field = tag + "." + names[idx]
            dest = only(by_name.get(field, ()))
            if (not dest or (dest, line) in roots or dest in d.chosen or only(by_handle[dest]) != field
                    or d.columns.get(dest) != key.name + "." + names[idx]
                    or d.declared[dest] and key not in d.declared[dest]):
                continue
            if incoming(b, i, n, dest, field, line):
                fields[dest, line] = key
    return fields
