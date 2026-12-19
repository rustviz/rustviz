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
from rv3_contact import anchors, column, on_site, qualifier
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


def subscript(b, n):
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
    if ((q["kind"] == "Shared") == mutable or not b.root(q["place"]["local"])
            or tuple(e["at"]) not in region_points(regions.get(str(q["region"]), ""))):
        return
    base, key = c.block["arguments"]
    if any(p["macros"] or p["span"] != p["callsite"] for p in (base, key)):
        return
    op = only(r for r in b.d.hir["operation"] if r[4] == b.owner and r[-1] == "index"
              and list(r[6:8]) == base["span"] and list(r[10:12]) == key["span"])
    if (not op or b.site(i)["span"] != base["span"] or c.site["span"] != [op[7], op[1]]
            or not op[0] == op[6] < op[7] < op[10] < op[11] < op[1]
            or op[2] != op[3] or op[2] != written_row(b, n)):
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
        b.record([q.result, i, w], [hit, proof], "write through indexed element reference", via=q.inputs())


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
            term = quote(f"Rust {verb}s {label} {how} for {q.text}.")
            short = kind + quote(f" {verb} of {label} for {q.text}.")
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
