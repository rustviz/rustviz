"""Checked arithmetic written back through a projected place.

The check moves field 1. Only its normal edge can deliver field 0
to the write. The read and the write must address the same slot.
"""
from rv3_contact import access_name, column, on_site
from rv3_departures import routes
from rv3_link_branch_products import condition
from rv3_link_index import subscript
from rv3_link_issuance import subject
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_subscripts import element, selected
from rv3_observe import READS, only, quote
from rv3_paths import written_row
from rv3_writes import checked, written


def update(b, i):
    w = b.events[i]
    p = w["place"]
    if (not p["projection"] or w["op"] != "Use" or w["successor"] is not None
            or w["repr"]["glue"] or w["unsize_slice"]):
        return
    j = checked(b, i)
    if j is None or not b.events[j]["move_out"]:
        return
    op = written(b, i)
    s = b.site(i)
    if (not op or op[-1] != "update" or s["macros"] or not s["span"] == s["callsite"] == list(op[:2])
            or op[2] != op[3] or not op[0] == op[6] < op[7] < op[10] < op[11] == op[1]):
        return
    l = b.events[j]["place"]["local"]
    a = only(b.defs[l])
    calc = b.events[a]
    block = b.blocks[calc["at"][0]]
    mode = {"AddWithOverflow": "+=", "SubWithOverflow": "-=", "MulWithOverflow": "*="}
    if (not block["checked"] or block["targets"] != block["checked_targets"]
            or only(t for t in block["targets"] if not b.blocks[t[0]]["cleanup"]) != w["at"]
            or mode.get(calc["operator"]) != b.d.source[op[7]:op[10]].decode().strip()
            or calc["type"] != f"({w['type']}, bool)" or b.v[l]["ty"] != calc["type"]):
        return
    flag = only(b.peers(block["end"], "Move", dict(local=l, projection=[dict(field=1)])))
    f = b.events[flag]
    if (f["op"] != "ArithmeticCheck" or f["ordinal"] != 0 or not f["move_out"]
            or f["type"] != "bool" or not f["copy_type"] or set(b.users[l]) != {flag, j}):
        return
    reads = []
    for point, ordinal, kind in ((calc["at"], 0, "Operator"), (block["end"], 1, "ArithmeticCheck")):
        k = only(k for k in b.peers(point, READS) if b.events[k]["ordinal"] == ordinal)
        if k is None:
            return
        e = b.events[k]
        if (e["k"] != "Copy" or not e["copy_type"] or e["move_out"] or e["op"] != kind
                or e["type"] != w["type"] or e["place"] != p or e["fields"] != w["fields"]):
            return
        reads.append(k)
    if any(b.site(k) != s for k in (j, a, flag, *reads)):
        return
    ref = list(b.peers(w["at"], "ReferentWrite"))
    if b.v[p["local"]]["ref"]:
        if (b.v[p["local"]]["immutable_ref"] or p["projection"][0] != "deref" or len(ref) != 1
                or b.events[ref[0]]["place"] != p or b.events[ref[0]]["successor"] is not None
                or b.site(ref[0]) != s):
            return
    elif ref:
        return
    return op, [i, j, *ref], reads[0]


def dot(b, i, m):
    if (m.role != "dot" or m.line != m.end or m.endpoints != (m.handle, None)
            or not on_site(b, i, m)):
        return False
    # Do not accept a stripped leg even when a prefix happens to name it.
    scope = routes(b.d, b.raw)
    legs = {s.lane for s, _ in b.d.strokes if s.role == "branch_line" and s.lane
            and s.handle == m.handle and s.line <= m.line <= s.end
            and scope.lane(s, b.site(i)["callsite"])}
    return legs == ({m.lane} if m.lane else set())


def say(b, i, t, left, right):
    def valid(m, seq, start, width):
        head = seq[start][0]
        return (bool(m.lane) or head != "On this path, ") and condition(b, i, m, head)
    hit = t.match(left, right, context=valid)
    if agreement(t, hit) is not None:
        return hit


def destination(b, i, op, read, m):
    p = b.events[i]["place"]
    l = p["local"]
    v = b.v[l]
    if not column(b, l, m, field=True):
        return
    if any(isinstance(step, dict) and "index" in step for step in p["projection"]):
        chain = selected(b, read, op[6:8])
        if chain and chain[0] == l and v["ref"] and column(b, l, m):
            return element(b, l, chain[1], m.column)
        return
    # In different arms the same column can represent different
    # bindings. Resolve the use against this particular dot.
    key = m.binding
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and op[6] <= u[0] < u[1] <= op[7])
    label = access_name(b, i, m)
    if (not label or not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    root = label.lstrip("*").partition(".")[0]
    lhs = b.d.source[op[6]:op[7]].decode()
    if (label.replace(root, b.root(l), 1) != lhs or "deref" not in p["projection"]
            or m.column not in (root, label.lstrip("*"))):
        return
    if not v["ref"] and p["projection"][0] == "deref" and not v["ty"].startswith("std::boxed::Box<"):
        return
    return label


def named(b, i, op, read):
    l = b.events[i]["place"]["local"]
    if any(k != i and b.events[k]["place"]["projection"] and written_row(b, k) == written_row(b, i)
           for k in b.defs[l]):
        return
    for t in b.participants[l]:
        if not dot(b, i, t.m) or not (dst := destination(b, i, op, read, t.m)):
            continue
        short = dst + " is written here."
        brief = "[Tt]" + quote(short[1:]) if dst.startswith("the ") else quote(short)
        hit = say(b, i, t, "[Tt]his assignment writes a new value to " + quote(dst + "."), brief)
        if not hit and b.v[l]["ref"] and (name := column(b, l, t.m)):
            place = "" if dst == "*" + name else " to " + dst
            tail = quote(f"{place} through the mutable reference {name}.")
            hit = say(b, i, t, "[Tt]his writes" + tail, "[Ww]rite" + tail)
        if hit:
            return hit


def indexed(b, i, op, read):
    w = b.events[i]
    p = w["place"]
    l = p["local"]
    if p["projection"] != ["deref"] or b.v[l]["ty"] != "&mut " + w["type"]:
        return
    n = only(k for k in b.defs[l] if not b.events[k]["place"]["projection"])
    if (n is None or not (q := subscript(b, n)) or not q.mutable or q.op[:2] != op[6:8]
            or not path_to(b, n, read) or not b.reaches(n, read) or set(b.defs[l]) != {n, i}):
        return
    owner = b.events[q.loan]["place"]
    src = owner["local"]
    v = b.v[src]
    if (owner["projection"] != (["deref"] if v["ref"] else [])
            or v["ty"] != ("&mut " if v["ref"] else "") + f"std::vec::Vec<{w['type']}>"
            or any(k != n and written_row(b, k) == written_row(b, n) and (other := subscript(b, k))
                   and other.mutable and b.events[other.loan]["place"] == owner for k in b.kind["CallResult"])):
        return
    for t in b.participants[src]:
        if not dot(b, i, t.m) or not on_site(b, n, t.m) or not (name := subject(b, q.loan, t.m)):
            continue
        key = quote(f"{name} mutably for {q.text}.")
        loan = say(b, q.loan, t, "Rust borrows " + key,
                   "[Mm]utable borrow of " + quote(f"{name} for {q.text}."))
        write = say(b, i, t, "[Tt]his assignment changes an element of " + quote(name + "."),
                    "[Ww]rite to an element of " + quote(name + "."))
        if loan and write:
            return q, [loan, write]


def updates(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (info := update(b, i)):
            continue
        op, ids, read = info
        store, operand, *refs = ids
        if b.root(b.events[i]["place"]["local"]):
            hit = named(b, i, op, read)
            if hit:
                b.record([store, *refs], [hit], "checked update through a projected place", via=[operand])
        elif proof := indexed(b, i, op, read):
            q, hits = proof
            # These clauses name the receiver loan and the write.
            # Neither states that indexing returned a reference.
            b.record([store, *refs], hits, "checked update through IndexMut",
                     via=[*q.inputs(), q.result, operand])
