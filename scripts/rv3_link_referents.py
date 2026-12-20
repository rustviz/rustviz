"""A write to the place behind a mutable reference.

For caller storage, identify the actual unmodified parameter and its
written projection. For a local loan, also require a receipt on the
referent itself. An earlier read or receipt of the pointer cannot
establish that the place was updated.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import access_name, column, field_at, resolved_use
from rv3_link_branch_products import continues, live, record
from rv3_link_issuance import reference
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot, say
from rv3_members import source
from rv3_observe import LEND, only, quote
from rv3_paths import written_row
from rv3_transfers import using
from rv3_writes import written


def binding(b, l, span, m):
    key = m.binding
    if (not key or key.body != b.body or key.local != l
            or b.d.by_definition.get((key.body, key.start, key.stop)) != key):
        return
    a, z = span
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and a <= h[0] < h[1] <= z)
    if (use and use[5:7] == (key.start, key.stop) and use[-1] == key.name
            and resolved_use(b, l, list(use[:2]), True)):
        return use


def place(b, i, op, m):
    w = b.events[i]
    p = w["place"]
    l = p["local"]
    use = binding(b, l, op[6:8], m)
    label = access_name(b, i, m)
    if not use or not label or label.lstrip("*") != m.column:
        return
    span = use[:2]
    for step, field in zip(p["projection"][1:], w["fields"], strict=True):
        if not isinstance(step, dict) or set(step) != {"field"}:
            return
        part = only(f for f in b.d.hir["field"] if f[4] == b.owner and op[6] <= f[0] < f[1] <= op[7]
                    and (f[6:8] == span or span == use[:2] and f[6] == op[6]
                         and b.d.source[f[6]:span[0]] == b"(*" and b.d.source[span[1]:f[7]] == b")"))
        if not part or str(part[-1]) != field:
            return
        span = part[:2]
    if w["fields"]:
        if span != op[6:8]:
            return
    elif (erased(w["type"]) != b.v[l]["ty"][5:] or use[1] != op[7]
          or b.d.source[op[6]:use[0]].strip() != b"*"):
        return
    return label


def value(b, i, op):
    """A single reference of the expected kind comes from this RHS."""
    sent = using(b, i)
    if sent is None:
        return
    ty = erased(b.events[i]["type"])
    e = b.events[sent]
    if (not ty.startswith("&") or e["k"] != "Move" or not e["move_out"]
            or e["copy_type"] == ty.startswith("&mut ") or e["fields"] or e["place"]["projection"]):
        return
    w = b.definition(sent)
    if (w is None or sole(b, w) != sent or not path_to(b, w, sent)
            or b.site(w)["span"] != list(op[10:12]) or b.site(w)["macros"]
            or b.site(w)["span"] != b.site(w)["callsite"] or b.events[w]["place"] != e["place"]
            or b.events[w]["type"] != e["type"] or erased(e["type"]) != ty
            or b.v[e["place"]["local"]]["ty"] != ty):
        return
    return w, sent


def pointee(b, i, op, w, sent):
    """Resolve the RHS in 'Writing through p makes y point to t'."""
    site = source(b, i, sent, w, edit=op)
    if (not site or site.what not in ("mutable", "immutable") or site.activation is not None
            or reference(b, site.read) != site.start or not live(b, site.read, i)):
        return
    if site.indirect:
        j, stage = site.indirect
        if (reference(b, j) != stage or not live(b, j, i)
                or erased(b.events[stage]["type"]) != erased(b.events[site.start]["type"])):
            return
    e = b.events[site.read]
    l = e["place"]["local"]
    if (not b.root(l) or e["place"]["projection"] or e["fields"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == op[10:12])
            or not resolved_use(b, l, list(op[10:12]), False)):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and op[10] <= h[0] < h[1] <= op[11])
    if not use or use[-1] != b.root(l):
        return
    name = only(set(column(b, l, t.m) for t in b.participants[l] if t.m.role == "dot"
                    and binding(b, l, op[10:12], t.m) and column(b, l, t.m)))
    if name:
        return name, [site.read, site.start, *site.indirect, sent]


def affected(b, i, op, a, name, cue, rhs):
    issue = issued(b, a)
    if (issue is None or not live(b, issue, i) or not b.reaches(a, i)
            or b.site(a)["macros"] or b.site(a)["span"] != b.site(a)["callsite"]):
        return
    q = b.events[issue]
    p = q["place"]
    root = p["local"]
    w = b.events[i]
    if (q["kind"] != "Mut { kind: Default }" or not b.root(root)
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == b.site(a)["span"])
            or not p["projection"] and erased(b.events[a]["type"]) != "&mut " + b.v[root]["ty"]):
        return
    parts = p["projection"] + w["place"]["projection"][1:]
    fields = q["fields"] + w["fields"]
    if len(parts) != len(fields) or any(not isinstance(d, dict) or "field" not in d for d in parts):
        return
    for t in b.participants[root]:
        m = t.m
        target = column(b, root, m, field=True)
        if not target or not dot(b, i, m) or not binding(b, root, b.site(a)["span"], m):
            continue
        addr = tuple(d["field"] for d in parts)
        if (target.split(".")[1:] != fields or any(
                field_at(b.d.members[m.binding], addr[:j+1]) != f for j, f in enumerate(fields))):
            continue
        intro = "[Tt]" + quote(f"his writes a new value to {target} through {name}.")
        hit = say(b, i, t, intro, quote(f"{target} is updated through {name}."))
        via = [a, issue]
        if not hit:
            src = pointee(b, i, op, *rhs)
            if not src:
                continue
            via.extend(src[1])
            hit = say(b, i, t, "[Ww]" + quote(f"riting through {name} makes {target} point to {src[0]}."),
                      quote(f"{target} now points to {src[0]}."))
        if continues(t, hit, cue):
            yield hit, via


def write(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    i = only(b.peers(e["at"], "Assignment", p))
    if (i is None or not b.root(l) or p["projection"][:1] != ["deref"] or not v["ref"]
            or v["immutable_ref"] or v["copy_type"] or not v["ty"].startswith("&mut ")
            or e["successor"] is not None or only(b.peers(e["at"], "ReferentWrite")) != n):
        return
    w = b.events[i]
    op = written(b, i)
    s = b.site(i)
    if (w["successor"] is not None or w["op"] != "Use" or w["unsize_slice"]
            or len(p["projection"]) != 1 + len(w["fields"]) or not op or op[-1] != "assign"
            or op[2] != op[3] or s["macros"] or s["span"] != s["callsite"]
            or not op[0] == op[6] < op[7] < op[10] < op[11] == op[1]
            or any(j != i and b.events[j]["place"] == p and written_row(b, i) == written_row(b, j)
                   for j in b.defs[l])):
        return
    rhs = value(b, i, op)
    if not rhs:
        return
    defs = [j for j in b.defs[l] if not b.events[j]["place"]["projection"]]
    kind = "mutable" if erased(w["type"]).startswith("&mut ") else "immutable"
    for t in b.participants[l]:
        if not dot(b, i, t.m) or not (dest := place(b, i, op, t.m)):
            continue
        hit = say(b, i, t, "[Tt]" + quote(f"his assignment writes a new {kind} reference to {dest}."),
                  quote(f"{dest} is written here."))
        if not hit:
            continue
        if v["arg"] and not defs:
            arg = only(k for k in b.kind["Parameter"] if b.events[k]["place"] == dict(local=l, projection=[]))
            key = t.m.binding
            if (arg is not None and not any(b.events[j]["k"] in LEND and not b.events[j]["place"]["projection"]
                                            and b.events[j]["kind"] != "Shared" for j in b.users[l])
                    and only(h for h in b.d.hir["parameter"] if h[4] == b.owner
                             and h[5] == l - 1 and h[0] <= key.start < key.stop <= h[1])):
                record(b, [i, n], [hit], "write to the place behind a caller parameter", [arg, *rhs])
        elif not v["arg"] and len(defs) == 1:
            name = dest.lstrip("*").partition(".")[0]
            proof = only(affected(b, i, op, defs[0], name, agreement(t, hit), rhs))
            if proof:
                record(b, [i, n], [hit, proof[0]], "write through a local loan and the change on its referent",
                       [*proof[1], *rhs])


def referents(b):
    for n in b.kind["ReferentWrite"]:
        if not b.rows[n]["rule"] and not b.reasons[n]:
            write(b, n)
