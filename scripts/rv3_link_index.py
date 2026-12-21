"""Receiver loans for Index and IndexMut, independently of the result.

The compiler gives the name of the overloaded trait call, the receiver
and key argument spans and a distinct result place. A caption naming
the borrow for a[i] proves the input. To account for the reference
coming back, require a separate use of that very result.
"""
from dataclasses import dataclass

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_inventory import region_points
from rv3_link_address import reaches_call
from rv3_link_issuance import paired, reference, subject
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import using


@dataclass
class Index:
    loan: int
    stage: int
    moved: int
    result: int
    op: tuple
    text: str
    mutable: bool

    def inputs(self):
        return self.loan, self.stage, self.moved


def subscript(b, n, *, nested=False, split=False):
    e = b.events[n]
    if e.get("callee") not in ("std::ops::Index::index", "std::ops::IndexMut::index_mut"):
        return
    c = call(b, n)
    r = e["place"]["local"]
    mutable = e["callee"] == "std::ops::IndexMut::index_mut"
    if (not c or c.result != n or c.block.get("call_source") != "OverloadedOperator"
            or not c.block["method"] or e["arity"] != 2 or 1 not in c.args or 0 in c.args
            or c.site["macros"] or c.site["span"] != c.site["callsite"]
            or e["place"]["projection"] or not b.scratch(r)
            or only(k for k in b.defs[r] if b.events[k]["place"] == e["place"]) != n
            or not b.v[r]["ref"] or b.v[r]["immutable_ref"] == mutable
            or b.v[r]["ty"] != erased(e["type"]) or not b.v[r]["ty"].startswith("&")
            or b.v[r]["ty"].startswith("&mut ") != mutable):
        return
    moved = c.args[1]
    read = b.events[moved]
    a = b.definition(moved)
    if (a is None or sole(b, a) != moved or read["k"] != "Move" or not read["move_out"]
            or read["copy_type"] == mutable or read["type"] != b.events[a]["type"]
            or not b.events[a]["auto_ref"]):
        return
    i = issued(b, a)
    if i is None or reference(b, i) != a or not reaches_call(b, i, c):
        return
    q = b.events[i]
    regions = b.raw["inferred" if q["loan"] is None else "indexed"]
    if ((q["kind"] == "Shared") == mutable or not nested and not b.root(q["place"]["local"])
            or tuple(e["at"]) not in region_points(regions.get(str(q["region"]), ""))):
        return
    base, key = c.block["arguments"]
    if any(p["macros"] or p["span"] != p["callsite"] for p in (base, key)):
        return
    op = only(r for r in b.d.hir["operation"] if r[4] == b.owner and r[-1] == "index"
              and list(r[6:8]) == base["span"] and list(r[10:12]) == key["span"])
    start, stop = c.site["span"]
    continuation = split and op and op[2] < op[3] and op[7] < start < op[10] and (
        not b.d.source[op[7]:start].strip() and b.d.source[start:op[10]] == b"[")
    if (not op or b.site(i)["span"] != base["span"] or stop != op[1]
            or start != op[7] and not continuation
            or not op[0] == op[6] < op[7] < op[10] < op[11] < op[1]
            or op[3] != written_row(b, n) or (op[2] != op[3] and not (
                split and op[2] == op[8] == op[9] == written_row(b, i)
                and op[3] == op[12] == op[13] and op[2] < op[3]))):
        return
    if 2 in c.args:
        read_key = c.args[2]
        origin = b.definition(read_key)
        if (origin is None or b.site(origin)["span"] != key["span"]
                or b.site(origin)["macros"] or b.site(origin)["callsite"] != key["span"]
                or b.events[read_key]["k"] != "Move" or not b.events[read_key]["move_out"]
                or sole(b, origin) != read_key or b.events[origin]["type"] != b.events[read_key]["type"]):
            return
    elif not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == op[10:12]):
        return
    return Index(i, a, moved, n, op, b.d.source[op[0]:op[1]].decode(), mutable)


def receiver_pair(b, q, m):
    """An elided receiver needs the bound dot and its exact call glyph."""
    if m.role != "dot" or not m.hit or m.end != m.line or m.endpoints != (m.handle, None):
        return False
    other = only(t.m for t in b.lines[m.line] if t.m.role == "call" and t.m.handle == m.handle)
    if (not other or not other.hit or other.lane or other.words != m.words or other.end != m.end
            or other.endpoints != m.endpoints or other.symbols != m.symbols or other.column != m.column
            or other.binding != m.binding or b.binding(other, m.handle) != m.binding):
        return False
    # A while body is a cycle in HIR. At a fork the dot need
    # not have a unique incoming line, so check the enclosing cycle
    # and a stroke of this handle on its body lane as well.
    if m.id in b.d.stroke_lanes:
        return b.d.stroke_lanes[m.id] == m.lane
    a, z = b.site(q.loan)["span"]
    lanes = {f"{h[5]}.0" for h in b.d.hir["cycle"] if h[4] == b.owner and h[6] <= a < z <= h[7]}
    visible = {s.lane for s, _ in b.d.strokes if s.handle == m.handle and s.role == "branch_line"
               and s.line <= m.line <= s.end and s.lane in lanes}
    return visible == ({m.lane} if m.lane else set())


def displayed_index(b, q, m):
    """A changing counter can be elided from a place name.

    The ellipsis establishes neither an index nor equality of two
    accesses. Require a unique subscript, and the actual second input
    copied from a redefined usize binding. Keep the exact HIR spelling
    in q.text for all source, holder and output checks.
    """
    loan = b.events[q.loan]["place"]
    l = loan["local"]
    root = b.root(l)
    if not root or loan["projection"] not in ([], ["deref"]):
        return q.text
    label = root + "[…]"
    if (not all(label in style for style in m.words)
            or m.role != "arrow" and not receiver_pair(b, q, m)):
        return q.text
    c = call(b, q.result)
    j = c.args.get(2)
    if (j is None or b.events[j]["ordinal"] != 2 or b.events[j]["type"] != "usize"
            or b.events[j]["fields"] or not b.events[j]["copy_type"] or b.site(j) != c.site
            or only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index"
                    and h[2:4] == q.op[2:4]) != q.op):
        return q.text
    i = b.definition(j)
    n = using(b, i) if i is not None else None
    if n is None:
        return q.text
    read = b.events[n]
    slot = read["place"]["local"]
    key = b.root(slot)
    if (not key or b.v[slot]["ty"] != "usize" or b.v[slot]["guard_ref"] or not b.v[slot]["copy_type"]
            or read["k"] != "Copy" or not read["copy_type"] or read["move_out"] or read["type"] != "usize"
            or read["fields"] or read["place"]["projection"] or b.events[i]["fields"]
            or b.events[j]["place"] != b.events[i]["place"] or b.site(n) != b.site(i)
            or b.site(i) != c.block["arguments"][1] or b.source(i) != key
            or not resolved_use(b, l, list(q.op[6:8]), True)
            or not resolved_use(b, slot, list(q.op[10:12]), True)
            or q.text != f"{root}[{key}]"
            or len({tuple(b.events[k]["at"]) for k in b.defs[slot]
                    if b.events[k]["k"] == "Assignment" and b.events[k]["place"] == read["place"]}) < 2):
        return q.text
    return label


def holder(b, q, t, source):
    """Explicit &a[i] or &mut a[i] assigned to the arrow's destination."""
    result = b.events[q.result]
    j = sole(b, q.result, {"Borrow"})
    if j is None:
        return
    e = b.events[j]
    dst = e["store"]["local"]
    if (e["place"] != dict(result["place"], projection=["deref"]) or e["store"]["projection"]
            or not b.root(dst) or e["kind"] != b.events[q.loan]["kind"] or not on_site(b, j, t.m)):
        return
    a = only(b.peers(e["at"], "Assignment", e["store"]))
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    if (a is None or issued(b, a) != j or erased(b.events[a]["type"]) != erased(result["type"])
            or tuple(e["at"]) not in region_points(regions.get(str(e["region"]), ""))
            or b.site(j)["span"] != b.site(j)["callsite"]):
        return
    x, y = b.site(j)["span"]
    if (b.site(j)["macros"] or not x < q.op[0] < y == q.op[1]
            or b.d.source[x:q.op[0]].strip() != (b"&mut" if q.mutable else b"&")
            or not only(r for r in b.d.hir["address"] if r[4] == b.owner and r[:2] == (x, y))):
        return
    art, adv = ("a mutable", "mutably") if q.mutable else ("an immutable", "immutably")
    src = b.events[q.loan]["place"]["local"]
    for arrow in b.overlays[0, src]:
        if (arrow.m.role != "arrow" or arrow.m.endpoints[0] != t.m.handle or arrow.m.end != t.m.line
                or not on_site(b, j, arrow.m) or not (name := column(b, dst, arrow.m, 1))):
            continue
        purpose = f" for {q.text} to supply {name}."
        kind = "[Mm]utable" if q.mutable else "[Ii]mmutable"
        hit = paired(b, q.loan, t, quote(f"Rust borrows {source} {adv}" + purpose),
                     kind + " borrow of " + quote(source + purpose))
        if not hit:
            continue
        into = source.lstrip("*")
        where = f"{art} reference into {into}."
        proof = arrow.match(quote(f"{name} now holds {where}"), quote(f"{name} gets {where}"),
                            context=qualifier(b, j))
        if not proof:
            phrase = f"the result of indexing {into}."
            proof = arrow.match(quote(f"{name} gets {art} reference by reborrowing {phrase}"),
                                quote(f"{name} reborrows {phrase}"), context=qualifier(b, j))
        if proof:
            b.record([*q.inputs(), q.result, j, a], [hit, proof], "indexed borrow delivered to its holder")
            return True


def write_through(b, q, t, source, hit):
    """Limit 'an element of v' to an unambiguous direct assignment."""
    result = b.events[q.result]
    p = dict(result["place"], projection=["deref"])
    owner = b.events[q.loan]["place"]
    if owner["projection"] or not b.v[owner["local"]]["ty"].startswith("std::vec::Vec<"):
        return
    r = p["local"]
    i = only(k for k in b.defs[r] if b.events[k]["place"] == p)
    if i is None or b.users[r]:
        return
    e = b.events[i]
    w = only(b.peers(e["at"], "ReferentWrite", p))
    if (w is None or e["op"] != "Use" or e["repr"]["glue"] or not b.reaches(q.result, i)
            or e["successor"] is not None or b.events[w]["successor"] is not None
            or erased(result["type"]) != "&mut " + erased(e["type"]) or not on_site(b, i, t.m)
            or b.v[owner["local"]]["ty"] != "std::vec::Vec<" + erased(e["type"]) + ">"):
        return
    operation = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "assign"
                     and list(h[:2]) == b.site(i)["span"] and h[6:8] == q.op[:2])
    if not operation or b.site(i)["macros"] or b.site(i)["callsite"] != b.site(i)["span"]:
        return
    proof = t.match("[Tt]his assignment changes an element of " + quote(source + "."),
                    "[Ww]rite to an element of " + quote(source + "."), context=qualifier(b, i))
    if proof:
        # The assignment does not itself say what indexing returned.
        b.record([i, w], [hit, proof], "write through indexed element reference",
                 via=[*q.inputs(), q.result])


def copy_out(b, q, hit):
    n = sole(b, q.result, {"Copy"})
    if n is None:
        return
    read = b.events[n]
    steps = read["place"]["projection"]
    if not read["copy_type"] or steps not in (["deref"], ["deref", "deref"]):
        return
    ty = erased(b.events[q.result]["type"])
    for depth, _ in enumerate(steps):
        if ty.startswith("&"):
            ty = ty.removeprefix("&mut ") if ty.startswith("&mut ") else ty[1:]
        elif depth == 1 and ty == "std::boxed::Box<" + erased(read["type"]) + ">":
            ty = erased(read["type"])
        else:
            return
    if ty != erased(read["type"]):
        return
    i = only(b.peers(read["at"], "Assignment"))
    if (i is None or using(b, i) != n or b.site(i)["macros"]
            or b.site(i)["callsite"] != b.site(i)["span"]):
        return
    e = b.events[i]
    l = e["place"]["local"]
    if (e["place"]["projection"] or e["type"] != read["type"] or not b.v[l]["copy_type"]
            or erased(e["type"]) != b.v[l]["ty"] or not b.root(l)):
        return
    x, y = b.site(i)["span"]
    expr = "*" * (len(steps) - 1) + q.text
    if (b.source(i) != expr or not x <= q.op[0] < y == q.op[1]
            or not only(r for r in b.d.hir["initializer"] if r[4] == b.owner and r[:2] == (x, y)
                        and r[10] <= b.v[l]["source"]["span"][0] < b.v[l]["source"]["span"][1] <= r[11])):
        return
    for t, name in anchors(b, l):
        if not on_site(b, n, t.m) or t.m.end != t.m.line or t.m.endpoints != (t.m.handle, None):
            continue
        what = quote(expr + " to " + name + ".")
        receipt = t.match("[Tt]his copies " + what, "[Cc]opy from " + what, context=qualifier(b, n))
        if receipt:
            b.record([q.result, i, n], [hit, receipt], "copy from indexed result", via=q.inputs())
            return


def indices(b):
    for n in b.kind["CallResult"]:
        if b.reasons[n] or b.rows[n]["rule"] or not (q := subscript(b, n)):
            continue
        l = b.events[q.loan]["place"]["local"]
        for t in b.participants[l]:
            m = t.m
            if not on_site(b, n, m) or not (label := subject(b, q.loan, m, roles=("dot", "call"))):
                continue
            if holder(b, q, t, label):
                break
            verb = "reborrow" if label.startswith("*") else "borrow"
            how, kind = ("mutably", "[Mm]utable") if q.mutable else ("immutably", "[Ii]mmutable")
            expr = displayed_index(b, q, m)
            term = quote(f"Rust {verb}s {label} {how} for {expr}.")
            short = kind + quote(f" {verb} of {label} for {expr}.")
            hit = paired(b, q.loan, t, term, short)
            if not hit:
                continue
            if any(not b.rows[j]["rule"] and not b.reasons[j] for j in q.inputs()):
                b.record(q.inputs(), [hit], "borrow supplying the index operation", via=[n])
            if q.mutable:
                write_through(b, q, t, label, hit)
            else:
                copy_out(b, q, hit)
            break
