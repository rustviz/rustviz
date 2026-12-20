"""Pass a shared reference stored in one field to a named parameter.

The argument is a field expression. The access is a dereference of
that field. Check the field index, its spelling in the argument, its
code link and both targets even when another field feeds the same
function on the same line.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, issued
from rv3_contact import access_name, on_site
from rv3_link_address import formal
from rv3_link_nested import ordinary
from rv3_link_phases import input_call
from rv3_link_ref_inputs import inside
from rv3_link_reused_fields import read
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import cycle, outcomes


def supply(b, i):
    e = b.events[i]
    if (e["op"] != "Ref" or not e["auto_ref"] or e["fields"] or e["place"]["projection"]
            or b.site(i)["macros"] or b.site(i)["lowering"]
            or b.site(i)["span"] != b.site(i)["callsite"]):
        return
    q = issued(b, i)
    if q is None:
        return
    loan = b.events[q]
    p = loan["place"]
    parts = p["projection"]
    if (loan["kind"] != "Shared" or loan["loan"] is not None or b.site(q) != b.site(i)
            or len(parts) != 2 or parts[1] != "deref" or not isinstance(parts[0], dict)
            or set(parts[0]) != {"field"} or len(loan["fields"]) != 1
            or not b.root(p["local"]) or not inside(b, q, i)):
        return
    j = sole(b, i, {"Move"})
    if (j is None or not b.events[j]["move_out"] or not b.events[j]["copy_type"]
            or b.events[j]["fields"] or not inside(b, q, j)):
        return
    c = input_call(b, i, j)
    if (not ordinary(b, c) or c.args != {1: j} or c.written[-2:] != (1, "call")
            or c.function != c.target() or c.block.get("method") or c.site["lowering"]
            or b.d.source[slice(*c.written[6:8])] != c.function.encode()
            or b.site(j) != c.site or b.events[j]["at"] != [e["at"][0], e["at"][1]+1]
            or cycle(b, e["at"][0]) or outcomes(b, e["at"][0])):
        return
    ret = b.events[c.result]
    param = formal(b, c, 1)
    end = only(k for k in b.peers(ret["at"], "LoanEnd") if edge_matches(b, q, k)
               and b.events[k]["successor"] == ret["successor"] and b.site(k) == c.site)
    if (param and end is not None and ret["arity"] == 1 and ret["callee"] == c.block["callee"]
            and ret["op"] == "Call" and ret["unit"] and ret["type"] == "()"):
        return q, j, c, param, end


def resolve(b, q, c):
    d = b.d
    e = b.events[q]
    l = e["place"]["local"]
    idx = e["place"]["projection"][0]["field"]
    name, = e["fields"]
    h = only(h for h in d.hir["field"] if h[:5] == c.argument(0)[:5])
    if (not h or h[-1] != name or h[6] != h[0] or h[8:10] != h[2:4]
            or d.source[h[7]:h[1]] != ("." + name).encode()):
        return
    use = only(u for u in d.hir["use"] if u[4] == b.owner and u[:4] == h[6:10])
    if not use or use[-1] != b.root(l) or d.source[slice(*use[:2])] != use[-1].encode():
        return
    key = d.by_definition.get((b.body, *use[5:7]))
    if (not key or key.local != l or key.name != use[-1]
            or not only(m for m in d.hir["member"] if m[4] == b.owner and m[:2] == use[5:7]
                        and m[5:] == (idx, name))
            or not only(m for m in d.hir["definition"] if m[4] == b.owner and m[:2] == use[5:7]
                        and m[-1] == key.name)
            or d.members[key].get((idx,)) != name
            or not only(k for k, spans in d.tokens.items()
                        if {use[:2], use[5:7]} <= spans and d.columns.get(k) == key.name)):
        return
    # Each visible receipt needs a unique argument on this row.
    label = key.name + "." + name
    if only(x for x in d.hir["argument"] if x[4] == b.owner and x[2:4] == h[2:4]
            and d.source[slice(*x[:2])] == label.encode()) == c.argument(0):
        return key, label, (h[7]+1, h[1])


def proofs(b):
    if b.body != b.owner or b.raw["kind"] != "Fn":
        return
    for i in b.kind["Assignment"]:
        data = supply(b, i)
        if not data:
            continue
        q, j, c, param, end = data
        info = resolve(b, q, c)
        if not info:
            continue
        key, label, token = info
        actor = "*" + label
        dest = param + " in " + c.function
        carriers = [only(t for t in b.participants[key.local] if t.m.role == kind
                         and t.m.line == c.written[2] and t.m.column == label)
                    for kind in ("dot", "call")]
        if not all(carriers) or not dot(b, q, carriers[0].m):
            continue
        root = carriers[0].m
        refs = []
        for t in carriers:
            m = t.m
            if (not m.hit or m.lane or m.end != m.line or m.binding != key
                    or m.handle != root.handle or m.endpoints != (m.handle, None)
                    or m.symbols != root.symbols or m.symbols[1]
                    or not m.symbols[0].endswith("." + b.events[q]["fields"][0])
                    or token not in b.d.tokens[m.handle] or access_name(b, q, m) != actor
                    or not all(on_site(b, k, m) for k in (q, i, j, c.result, end))):
                break
            ref = read(t, "", [f"{dest} receives an immutable borrow of {actor}.",
                               f"The immutable borrow of {actor} ends when {c.function} returns."],
                       [f"Immutable borrow of {actor} for {dest}.",
                        f"The immutable borrow of {actor} ends on return from {c.function}."])
            if ref:
                refs.append(ref)
        if len(refs) == 2:
            yield [i, j], refs, [q, c.result, end]


def field_parameters(b):
    for ids, refs, via in proofs(b):
        b.record(ids, refs, "parameter borrows through this reference field", via=via)
