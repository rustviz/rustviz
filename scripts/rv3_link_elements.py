"""Inputs to the actual array used by vec!.

The scratch value is moved into the array even for a Copy type. Trace
the user's operation separately, and preserve its own transfer kind.
"""
from rv3_arguments import sole
from rv3_borrows import erased, macro_call
from rv3_calls import call
from rv3_contact import access_name, anchors, indefinite, on_site, qualifier, resolved_use
from rv3_link_payloads import agreement
from rv3_literals import Product, literal
from rv3_observe import READS, only, quote
from rv3_products import field_of
from rv3_receipts import inputs
from rv3_results import result_names, vec_array
from rv3_transfers import consequence, noncopy, tuple_fields, using
from rv3_vectors import elements, loan, source_note


def placed(b, i, t):
    m = t.m
    return (m.role == "dot" and m.line == m.end and m.endpoints == (m.handle, None)
            and on_site(b, i, m))


def stored(b, n, t, dest, what):
    return t.match(quote(dest + " receives " + what + "."),
                   "[Ss]" + quote("tore " + what + " in " + dest + "."), context=qualifier(b, n))


def supply(b, src, r, what, idx, fields):
    pos = "element " + str(idx) + " of the new vector."
    for field in reversed(fields):
        pos = field_of(pos, str(field))
    short = ("[Aa]" if what.startswith("a") else "[Tt]") + quote(what[1:] + " supplies " + pos)
    return src.match("[Tt]" + quote("his provides " + what + " for " + pos),
                     short, context=qualifier(b, r))


def references_in_pair(b, j, idx, route, fields):
    path, via, actor, kind = route
    if via or len(path) != 2 or path[0] != actor:
        return
    for src in b.participants[b.events[actor]["place"]["local"]]:
        name = access_name(b, actor, src.m)
        if not name or not placed(b, actor, src) or not on_site(b, j, src.m):
            continue
        what = ("an " if kind == "immutable" else "a ") + kind + " reference to " + name
        if note := supply(b, src, actor, what, idx, fields):
            yield note


def reference(b, j, idx, n, w, span, t, dest, fields=()):
    route = loan(b, w, span)
    if not route:
        return
    path, via, actor, kind = route
    ty = b.v[b.events[n]["place"]["local"]]
    if (not ty["ref"] or ty["immutable_ref"] != (kind == "immutable")
            or any(b.events[r]["place"] != b.events[i]["store"] for i, r in zip(path[::2], path[1::2], strict=True))):
        return
    notes = (references_in_pair(b, j, idx, route, fields) if any(isinstance(v, int) for v in fields)
             else source_note(b, j, idx, *route, fields))
    for note in notes:
        src = b.by_target[note[0]]
        if not placed(b, actor, src) or agreement(src, note) is None:
            continue
        name = "the target of index’s result" if via else access_name(b, actor, src.m)
        if name:
            hit = stored(b, n, t, dest, indefinite(ty) + " to " + name)
            if agreement(t, hit) is not None:
                return [n], [note, hit], [*path, *via], "reference stored at vector index"


def named_input(b, j, idx, n, w, span, t, dest, fields=()):
    r = using(b, w)
    if r is None:
        return
    read = b.events[r]
    local = read["place"]["local"]
    copied = read["k"] == "Copy" and read["copy_type"] and not read["move_out"]
    if (not (copied or noncopy(read)) or read["copy_type"] != b.events[n]["copy_type"]
            or not b.root(local) or not resolved_use(b, local, list(span), not read["place"]["projection"])
            or b.site(r)["macros"] or tuple(b.site(r)["span"]) != span
            or erased(read["type"]) != erased(b.events[n]["type"])):
        return
    for src in b.participants[local]:
        if not placed(b, r, src) or not on_site(b, j, src.m) or not (label := access_name(b, r, src.m)):
            continue
        what = ("a copy of " if copied else "the value moved from ") + label
        hit = stored(b, n, t, dest, what)
        if agreement(t, hit) is None:
            continue
        note = supply(b, src, r, what, idx, fields)
        if agreement(src, note) is None:
            continue
        if copied:
            return [r, w, n], [note, hit], [], "named copy into vector element"
        lost = consequence(b, r, label, dest, src.m.line)
        if lost:
            return [r, w, n], [note, lost, hit], [], "named move into vector element"


def call_input(b, j, idx, n, w, span, t, dest, fields=()):
    c = call(b, w)
    if not c or c.result != w or not on_site(b, w, t.m):
        return
    mac = macro_call(b, w)
    if mac:
        if (mac[1] != "vec" or mac[2] != span or mac == macro_call(b, j)
                or vec_array(b, c) is None):
            return
    elif (not c.written or c.written[:2] != span or c.target() not in c.names()
          or c.block.get("call_source") != "Normal"):
        return
    ty = b.v[b.events[n]["place"]["local"]]
    noun = indefinite(ty)
    verb = "received" if ty["copy_type"] else "moved"
    for fn in result_names(b, c):
        full = f"{dest} now holds {noun} {verb} from {fn}’s result."
        brief = f"{dest} gets {noun} from {fn} ({verb})."
        hit = t.match(quote(full), quote(brief), context=qualifier(b, n))
        if not hit and ty["ty"] == "std::string::String" and noncopy(b.events[n]):
            hit = t.match(quote(f"{dest} now owns a String moved from {fn}’s result."),
                          quote(f"{dest} gets a String from {fn} (moved)."), context=qualifier(b, n))
        if agreement(t, hit) is not None:
            return [w, n], [hit], [], "call result at vector index"


def reference_tuple(b, w, span):
    """Borrowck prints the two regions that the tuple local erases."""
    e = b.events[w]
    l = e["place"]["local"]
    shape = e["aggregate"]
    types = tuple_fields(erased(e["type"]))
    if (not shape or not types or not all(ty.startswith("&") for ty in types)
            or e["place"]["projection"] or not b.scratch(l) or only(b.defs[l]) != w
            or b.site(w)["macros"] or b.v[l]["ty"] != erased(e["type"])
            or shape["kind"] != "tuple" or shape["arity"] != 2 or shape["constants"]):
        return
    hir = only(r for r in b.d.hir["product_expr"] if r[4] == b.owner
               and r[:2] == span and r[6:] == ("tuple", 2))
    ops = inputs(b, w)
    if not hir or not ops or set(ops) != {0, 1}:
        return
    parts = [r for r in b.d.hir["member_expr"] if r[4:6] == hir[4:6]]
    members = {r[6]: list(r[:2]) for r in parts if span[0] < r[0] < r[1] < span[1]}
    if (len(parts) == 2 and members.keys() == ops.keys() and members[0][1] < members[1][0]
            and all(erased(b.events[i]["type"]) == types[pos] for pos, i in ops.items())):
        return Product(w, l, shape, ops, members, "a temporary tuple")


def product(b, j, idx, n, w, span, t, dest, parents=()):
    """Every field must arrive, even if the remaining inputs are constants."""
    q = literal(b, w) or reference_tuple(b, w, span)
    if (not q or q.shape["kind"] not in ("struct", "tuple") or tuple(b.site(w)["span"]) != span
            or not on_site(b, w, t.m)):
        return
    rows = [w, n]
    hits = []
    via = []
    fields = q.shape.get("fields")
    for pos, written in q.members.items():
        part = fields[pos] if fields else pos
        member = dest + "." + str(part)
        if pos in q.shape["constants"]:
            hit = t.match(quote(member + " now holds the assigned value."),
                          quote(member + " gets its value."), context=qualifier(b, w))
            if agreement(t, hit) is None:
                return
            hits.append(hit)
            continue
        item = q.operands[pos]
        source = b.definition(item)
        e = b.events[item]
        v = b.v[e["place"]["local"]]
        if (source is None or e["k"] != "Move" or not e["move_out"] or sole(b, source, READS) != item
                or v["ty"] != erased(e["type"]) or v["copy_type"] != e["copy_type"]
                or b.events[source]["type"] != e["type"] or b.site(source)["callsite"] != written
                or b.site(item)["span"] != list(span)):
            return
        child = handlers.get(b.events[source].get("op"))
        proof = child and child(b, j, idx, item, source, tuple(written), t, member, (part, *parents))
        if not proof:
            return
        rows.extend(proof[0])
        hits.extend(proof[1])
        via.extend(proof[2])
    return rows, hits, via, "complete product stored at vector index"


handlers = {"Use": named_input, "Ref": reference, "Call": call_input, "Aggregate": product}


def vector_inputs(b):
    for j in b.kind["CallResult"]:
        q = b.events[j]
        if q.get("callee") != "std::boxed::box_assume_init_into_vec_unsafe":
            continue
        l = q["place"]["local"]
        c = call(b, j)
        if (q["place"]["projection"] or not b.root(l) or not c or c.result != j
                or erased(q["type"]) != b.v[l]["ty"]):
            continue
        for stage, idx, n, w, span in elements(b, c):
            read = b.events[n]
            slot = b.v[read["place"]["local"]]
            observe = handlers.get(b.events[w].get("op"))
            if (not observe or b.rows[n]["rule"] or b.reasons[n]
                    or erased(read["type"]) != slot["ty"] or read["copy_type"] != slot["copy_type"]):
                continue
            for t, name in anchors(b, l):
                if not placed(b, j, t) or not on_site(b, n, t.m):
                    continue
                result = observe(b, j, idx, n, w, span, t, name + "[" + str(idx) + "]")
                if result:
                    rows, hits, via, reason = result
                    b.record(rows, hits, reason, via=[j, stage, *via])
                    break
