"""Additional proofs for a constructed input with an existing owner or call.

Use the compiler exports, the HIR span for the precise operand, both
surface readings and the same pointer target as the existing receipt.
No tooltip verifier state is available to this reader.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import on_site
from rv3_link_arguments import argument
from rv3_link_constructed_members import (
    Member, call_product, constructed, explain, hir_literal, member, owner,
    state, unique_move, vec_parts,
)
from rv3_link_nested import endpoint, ordinary, producer
from rv3_link_patterns import path_to, positional
from rv3_literals import literal
from rv3_observe import READS, only
from rv3_receipts import inputs


def prefix(hit, receipt):
    return hit and receipt and hit[0] == receipt[0] and all(
        sum(a) == z[0] for a, z in zip(hit[1:], receipt[1:], strict=True))


def supports(b, t, *ids):
    """One prior claim must tie all these effects to this very mark."""
    for k in b.reasons.get(ids[0], ()):
        indices, citations, _ = b.conclusions[k]
        if set(ids) <= set(indices):
            ref = only(r for r in citations if r[0] == t.target)
            if ref:
                return ref


def record_input(b, c, q, j):
    """Recover the nonconstant slots of an actual argument. Keep each
    ordinal, also for the second of two arguments of the same type.
    """
    ops = q.operands
    if not ops or q.shape["kind"] not in ("struct", "enum"):
        return
    slots = []
    for pos in ops:
        x = member(b, q, pos)
        if not x:
            # A standard vec![] is a macro. Its expansion is certified
            # by producer() and its callsite must be the entire field.
            read = ops[pos]
            make = b.definition(read)
            if make is None or not unique_move(b, make, read):
                return
            maker = call(b, make)
            if (not maker or maker.result != make or producer(b, maker) != "vec!"
                    or maker.block["arguments"]
                    or b.site(make)["callsite"] != list(q.members[pos])):
                return
            x = Member(q.event, pos, read, make, tuple(q.members[pos]))
            label = "The empty vector"
        else:
            label = constructed(b, x)
        if not label:
            return
        if q.shape["kind"] == "struct":
            where = "field " + q.shape["fields"][pos]
        elif q.shape["arity"] == 1:
            where = "the " + q.shape["name"] + " payload of this argument"
        else:
            return
        slots.append((x, f"{label} moves into {where}."))
    slots.sort(key=lambda pair: pair[0].span)
    if any(not path_to(b, a.writer, z.writer)
           for (a, _), (z, _) in zip(slots, slots[1:])):
        return
    ids = [i for x, _ in slots for i in x.ids]
    return ids, [s for _, s in slots]


def installed_inputs(b):
    for i in b.kind["Assignment"]:
        if not b.events[i].get("aggregate") or not b.reasons.get(i):
            continue
        j = sole(b, i, READS)
        if j is None or b.events[j].get("op") != "Call":
            continue
        c = argument(b, i, j)
        if not ordinary(b, c):
            continue
        q = literal(b, i) or positional(b, i)
        if not q:
            continue
        steps = record_input(b, c, q, j)
        if not steps:
            continue
        ids, captions = steps
        for t in b.lines[c.written[8]]:
            path = endpoint(b, c, t.m)
            dest = supports(b, t, i, j)
            if path and dest and on_site(b, i, t.m):
                hit = explain(b, t, ids, captions)
                if prefix(hit, dest):
                    state(b, ids, [hit, dest], "constructor moved to field of passed argument",
                          [i, j, *path], unbound="fn")


def value_to_call(b, c, j):
    """Literal-only aggregate or tuple of constructors. A Move of a
    Copy argument conveys the value only. Never imply ownership loss.
    """
    e = b.events[j]
    pos = e["ordinal"]
    if (pos != 1 or len(c.block["arguments"]) != 1 or c.args != {pos: j}
            or e["op"] != "Call" or e["place"]["projection"]):
        return
    i = b.definition(j)
    if i is None or b.events[i].get("op") != "Aggregate":
        return
    w = b.events[i]
    if (b.site(i) != c.block["arguments"][0] or not c.argument(0)
            or c.argument(0)[:2] != tuple(b.site(i)["span"]) or sole(b, i, READS) != j
            or w["place"] != e["place"] or w["type"] != e["type"] or not path_to(b, i, j)
            or b.v[w["place"]["local"]]["copy_type"] != e["copy_type"]):
        return
    packed = call_product(b, c, j)
    if packed:
        return packed
    q = literal(b, i) or positional(b, i)
    if not q:
        return
    s = q.shape
    literals = [hir_literal(b, tuple(q.members[k])) for k in s["constants"]]
    if not all(literals) or not s["constants"] or s["constants"] != list(range(s["arity"])) or q.operands:
        return
    if s["kind"] == "tuple" and s["arity"] in (2, 3) and e["copy_type"] and not c.block.get("method"):
        return [i, j], [f"{c.target()} receives ({', '.join(literals)})."]
    if s["kind"] == "struct" and s["arity"] == 1 and unique_move(b, i, j) and not c.block.get("method"):
        name, field = s["adt"], s["fields"][0]
        if field == "0":
            what, short = f"{name}({literals[0]})", f"{name}(…)"
        else:
            what, short = f"{name} {{ {field}: {literals[0]} }}", f"{name} {{ … }}"
        return [i, j], [f"{what} moves as a whole.", f"{c.target()} receives {short}."]


def nested_box(b, c, j, ids, words):
    from rv3_link_nested import argument as inner
    if c.block["callee"] != "std::boxed::Box::<T>::new" or c.target() != "Box::new":
        return
    q = literal(b, b.definition(j))
    if not q or q.shape["kind"] not in ("tuple", "struct"):
        return
    z = sole(b, c.result, READS)
    if z is None or not unique_move(b, c.result, z):
        return
    parent = call(b, z)
    if (not ordinary(b, parent) or parent.block["callee"] != c.block["callee"]
            or parent.target() != c.target() or parent.args != {1: z}
            or not inner(b, parent, c.result, z) or parent.written[8] != c.written[8]):
        return
    line = c.written[8]
    names = {parent.written[6:8], c.written[6:8]}
    # One shared handle, two nested tokens, a return arrow that
    # independently establishes this exact chain of Box calls.
    if len(names) != 2:
        return
    glyphs = [t for t in b.lines[line] if t.m.role == "fn" and t.m.symbols[0] == c.target()
              and names <= b.d.tokens.get(t.m.handle, set()) and t.m.line == t.m.end
              and not t.m.binding and not t.m.column and not t.m.endpoints[0]]
    arrow = only(a for a in b.lines[line] if a.m.role == "arrow"
                 and supports(b, a, c.result, z, parent.result))
    if not arrow or not on_site(b, parent.result, arrow.m):
        return
    outer = only(t for t in glyphs if t.m.endpoints == arrow.m.endpoints and
                 t.m.symbols == arrow.m.symbols and t.m.lane == arrow.m.lane)
    if not outer or {a[6:8] for a in b.d.hir["application"] if a[4] == b.owner and a[8] == line
                     and a[6:8] in b.d.tokens.get(outer.m.handle, set())} != names:
        return
    dest = supports(b, arrow, c.result, z, parent.result)
    if q.shape["kind"] == "tuple":
        if words[-1] != "The tuple moves to Box::new." or len(glyphs) != 1:
            return
        t = outer
        caption = "The tuple moves to the inner Box::new."
    else:
        # The outer invocation already has the returned-value glyph.
        # Its only argument is the inner result (Box, not the record).
        # Require a second and separate glyph for the inner record.
        t = only(t for t in glyphs if t.m.endpoints == (None, None) and not t.m.symbols[1])
        if (len(glyphs) != 2 or not t or t == outer or t.m.lane != outer.m.lane
                or not outer.m.endpoints[1] or t.m.handle != outer.m.handle
                or any(seq != [("", "Box::new")] for seq in outer.words)
                or b.events[c.result]["type"] == b.events[j]["type"]
                or words[-1] != f"The {q.shape['adt']} moves to Box::new."):
            return
        caption = f"Box::new receives {q.shape['adt']} {{ … }}."
    hit = explain(b, t, ids, [*words[:-1], caption])
    if hit and all(list(ref) == [0, len(seq)] for ref, seq in zip(hit[1:], t.words, strict=True)):
        state(b, ids, [hit, dest], "constructor moved to inner Box argument",
              [c.result, z, parent.result], unbound="fn")


def arrived(b):
    for i in b.kind["CallResult"]:
        c = call(b, i)
        if not ordinary(b, c) or c.result != i or len(c.args) != 1:
            continue
        j = only(c.args.values())
        if j is None or not (proof := value_to_call(b, c, j)):
            continue
        ids, words = proof
        nested_box(b, c, j, ids, words)
        for t in b.lines[c.written[8]]:
            m = t.m
            if not on_site(b, i, m):
                continue
            if m.role == "fn" and words[-1] == "The array moves to into_iter as its receiver.":
                path = endpoint(b, c, m)
                if path:
                    hit = explain(b, t, ids, [*words[:-1], "The array moves as into_iter’s receiver."])
                    if hit:
                        state(b, ids, [hit], "array of constructed tuple moved to receiver", path, unbound="fn")
            if m.role == "arrow" and m.line == m.end and (dest := owner(b, t, i)):
                hit = explain(b, t, ids, words)
                if prefix(hit, dest):
                    state(b, ids, [hit, dest], "literal aggregate passed to call before result",
                          [i], unbound="arrow")


def temporary_tuple(b):
    for i in b.kind["Assignment"]:
        e = b.events[i]
        if not e.get("aggregate") or not b.reasons.get(i):
            continue
        q = literal(b, i)
        if not q or q.shape["kind"] != "tuple" or q.shape["arity"] != 2 or set(q.operands) != {0, 1}:
            continue
        a, z = (member(b, q, k) for k in (0, 1))
        if not a or not z or not path_to(b, a.writer, z.writer):
            continue
        left, right = constructed(b, a), constructed(b, z)
        if not left or not right:
            continue
        ids = [*a.ids, *z.ids]
        for t in b.participants[q.local]:
            m = t.m
            dest = owner(b, t, i)
            if (not dest or m.role != "dot" or m.handle not in b.d.temp_bindings
                    or m.binding.body != b.body or m.binding.local != q.local or not on_site(b, i, m)):
                continue
            hit = explain(b, t, ids, [
                f"{left} and {right} move into temporary tuple fields 0 and 1, respectively."])
            if prefix(dest, hit):
                state(b, ids, [dest, hit], "tuple constituents before borrow of temporary", [i])


def routes(b):
    installed_inputs(b)
    arrived(b)
    temporary_tuple(b)
    edges(b)
    receivers(b)
    compared_pairs(b)
    replaced_array(b)


def whole(b, t, ids, a, z=None):
    """Require the entire two-style mark. No credit from neighboring prose."""
    from rv3_contact import qualifier
    from rv3_link_payloads import agreement
    from rv3_observe import quote
    from rv3_paths import check_path
    hit = t.match(list(map(quote, a)), list(map(quote, z or a)), context=qualifier(b, ids[0]))
    cue = agreement(t, hit)
    if (cue is not None and all(ref == [0, len(seq)] for ref, seq in zip(hit[1:], t.words, strict=True))
            and all(on_site(b, i, t.m) and check_path(b, i, t.m, cue) for i in ids)):
        return hit


def temporaries(b, local, i):
    for t in b.participants[local]:
        m = t.m
        if (m.role == "dot" and m.binding and m.binding.local == local and m.binding.body == b.body
                and b.d.temp_bindings.get(m.handle) == m.binding and m.line == m.end and on_site(b, i, m)):
            yield t


def temporary_vector(b, i, parts):
    from rv3_destruction import single_runtime
    from rv3_link_constructed_members import string_result
    if len(parts) != 1:
        return
    x = parts[0]
    l = b.events[i]["place"]["local"]
    if (b.events[x.outer]["aggregate"]["arity"] != 1 or x.pos != 0
            or not b.scratch(l) or only(b.defs[l]) != i):
        return
    label = constructed(b, x)
    if not label:
        fn = string_result(b, x)
        if not fn:
            return
        label = f"{fn}’s result"
    caption = f"{label} moves into element 0 of this temporary vector."
    for t in temporaries(b, l, i):
        if [t.m.binding.start, t.m.binding.stop] != b.site(i)["callsite"]:
            continue
        for drop in b.kind["DropSite"]:
            if b.events[drop]["place"] != b.events[i]["place"] or b.definition(drop) != i:
                continue
            run = single_runtime(b, drop)
            if run is None or not path_to(b, i, drop):
                continue
            hit = whole(b, t, [*x.ids, i, drop], [caption, "Rust drops this temporary here."],
                        [caption, "This temporary dropped."])
            if hit:
                state(b, x.ids, [hit], "vector member before discarded temporary", [x.outer, i, drop, run])
        for j in b.kind["Borrow"]:
            e = b.events[j]
            if (e["place"] != b.events[i]["place"] or e["kind"] != "Shared" or not e.get("store")
                    or e["store"]["projection"] or b.definition(j) != i or not path_to(b, i, j)):
                continue
            l2 = e["store"]["local"]
            name = b.root(l2)
            store = only(n for n in b.peers(e["at"], "Assignment") if b.events[n]["place"] == e["store"])
            if not name or store is None or not b.reasons.get(store) or not b.v[l2]["immutable_ref"]:
                continue
            hit = whole(b, t, [*x.ids, i, j], [caption, f"{name} receives an immutable reference to vec!’s result."],
                        [caption, f"vec!’s result borrowed for {name} (immutable)."])
            if hit:
                state(b, x.ids, [hit], "constructor in borrowed vector", [x.outer, i, j, store])


def loop_vector(b, i, parts):
    from rv3_transfers import using
    if len(parts) != 2 or [x.pos for x in parts] != [0, 1]:
        return
    x, y = parts
    if (x.outer != y.outer or b.events[x.outer]["aggregate"]["arity"] != 2
            or not path_to(b, x.writer, y.writer)):
        return
    a, z = constructed(b, x), constructed(b, y)
    j = sole(b, i, READS)
    if not a or not z or j is None or not unique_move(b, i, j):
        return
    c = call(b, j)
    if (not c or c.args != {1: j} or c.block.get("callee") != "std::iter::IntoIterator::into_iter"
            or c.site["lowering"] != ["Desugaring(ForLoop)"] or c.site["macros"]
            or c.site["span"] != b.site(i)["callsite"]):
        return
    sent = sole(b, c.result, READS)
    if sent is None or not unique_move(b, c.result, sent):
        return
    store = only(b.peers(b.events[sent]["at"], "Assignment"))
    if store is None or using(b, store) != sent or b.site(store) != c.site:
        return
    dst = b.events[store]["place"]
    if (dst["projection"] or only(b.defs[dst["local"]]) != store
            or not b.events[store]["type"].startswith("std::vec::IntoIter<")):
        return
    text = [f"{a} and {z} move into vector elements 0 and 1, respectively.", "The vector moves to into_iter."]
    for t in temporaries(b, dst["local"], store):
        ids = [*x.ids, *y.ids]
        via = [x.outer, i, j, c.result, sent, store]
        hit = whole(b, t, ids + via, [*text, "The loop gets its items from this iterator."],
                    [*text, "The loop receives its iterator."])
        if hit:
            state(b, ids, [hit], "constructor pair in vector supplying loop", via)


def range_receiver(b, c):
    """Both numeric endpoints must be constants in the lang-item range."""
    if not c.block.get("method") or c.written[-1] != "method" or 1 not in c.args:
        return
    j = c.args[1]
    i = b.definition(j)
    if i is None or not unique_move(b, i, j) or b.events[j].get("ordinal") != 1:
        return
    e = b.events[i]
    s, q = b.site(i), e.get("aggregate")
    if (not q or not e["type"].startswith("std::ops::Range<") or q["adt"] != "Range"
            or q["fields"] != ["start", "end"] or q["constants"] != [0, 1]
            or s["macros"] or s["lowering"] != ["Desugaring(RangeExpr)"] or inputs(b, i) != {}
            or not c.argument(0) or list(c.argument(0)[:2]) != s["callsite"]):
        return
    expr = only(r for r in b.d.hir["product_expr"] if r[4] == b.owner and list(r[:2]) == s["callsite"]
                and r[6:] == ("struct", 2))
    if not expr:
        return
    fields = [(r[6], hir_literal(b, r[:2])) for r in b.d.hir["member_expr"] if r[4:6] == expr[4:6]]
    if [k for k, _ in fields] != ["start", "end"] or not all(v for _, v in fields):
        return
    label = fields[0][1] + ".." + fields[1][1]
    for t in b.lines[c.written[8]]:
        if t.m.role != "arrow" or t.m.line != t.m.end or not on_site(b, c.result, t.m):
            continue
        ref = owner(b, t, c.result)
        hit = explain(b, t, [i, j], [f"The range {label} moves to {c.target()} as its receiver."])
        if prefix(hit, ref):
            state(b, [i, j], [hit, ref], "range constructed and passed as receiver", [c.result], unbound="arrow")


def reborrowed_variant(b, c):
    from rv3_borrows import issued
    if c.block.get("method") or set(c.args) != {1} or len(c.block["arguments"]) != 1:
        return
    sent = c.args[1]
    last = b.definition(sent)
    if last is None or b.events[last].get("op") != "Ref":
        return
    end = issued(b, last)
    if end is None or b.events[end]["kind"] != "Shared":
        return
    ptr = b.events[end]["place"]
    if (ptr["projection"] != ["deref"] or not b.scratch(ptr["local"])
            or not b.v[ptr["local"]]["immutable_ref"] or not path_to(b, last, sent)):
        return
    first = only(b.defs[ptr["local"]])
    if first is None or not path_to(b, first, end):
        return
    start = issued(b, first)
    if (start is None or b.events[start]["kind"] != "Shared" or b.site(start) != b.site(end)
            or b.site(end) != c.block["arguments"][0] or not c.argument(0)
            or list(c.argument(0)[:2]) != b.site(end)["span"]):
        return
    make = b.definition(start)
    q = make is not None and positional(b, make)
    if (not q or q.shape["kind"] != "enum" or q.shape["arity"] != 2 or not path_to(b, make, start)
            or len(q.operands) != 1 or len(q.shape["constants"]) != 1):
        return
    k = only(q.operands)
    x = member(b, q, k)
    if not x or not (v := constructed(b, x)):
        return
    ord_ = ("first", "second")[k]
    tag = q.shape["name"]
    for t in b.lines[c.written[8]]:
        if t.m.role != "arrow" or t.m.line != t.m.end or not (ref := owner(b, t, c.result)):
            continue
        ids = [*x.ids, make, start, first, end, last, sent, c.result]
        hit = explain(b, t, ids, [f"{v} moves into the {ord_} field of {tag}.",
                                  f"{c.target()} receives an immutable reference to that {tag} value."])
        if prefix(hit, ref):
            state(b, x.ids, [hit, ref], "constructed field before shared argument", ids[2:], unbound="arrow")


def edges(b):
    for i in b.kind["CallResult"]:
        if b.events[i].get("callee") == "std::boxed::box_assume_init_into_vec_unsafe":
            parts = list(vec_parts(b, i))
            temporary_vector(b, i, parts)
            loop_vector(b, i, parts)
        elif b.reasons.get(i):
            c = call(b, i)
            if ordinary(b, c) and c.result == i:
                range_receiver(b, c)
                reborrowed_variant(b, c)


def empty_receiver(b, c):
    """Method on a fresh record. The empty macro expansion must feed
    this exact field, even if it has no elements to describe.
    """
    if (not c.block.get("method") or c.written[-1] != "method"
            or len(c.block["arguments"]) != 1 or set(c.args) != {1}):
        return
    j = c.args[1]
    i = b.definition(j)
    if i is None or not unique_move(b, i, j) or not argument(b, i, j):
        return
    q = literal(b, i)
    if not q or q.shape["kind"] != "struct" or len(q.operands) != 1:
        return
    k, read = next(iter(q.operands.items()))
    first = b.definition(read)
    if first is None or not unique_move(b, first, read):
        return
    m = call(b, first)
    if (not m or producer(b, m) != "vec!" or m.result != first or m.block["arguments"]
            or m.block["callee"] != "std::vec::Vec::<T>::new"
            or b.site(first)["callsite"] != q.members[k]):
        return
    t = only(t for t in b.lines[c.written[8]] if endpoint(b, c, t.m))
    if t:
        ids = [first, read, i, j]
        hit = whole(b, t, ids, [f"The empty vector moves into field {q.shape['fields'][k]}.",
                                f"{c.target()} receives {q.shape['adt']} {{ … }}."])
        if hit:
            state(b, [first, read], [hit], "empty vector as field of method receiver",
                  [i, j, c.result], unbound="fn")


def nested_list(b, i):
    from rv3_contact import anchors
    from rv3_vectors import elements
    from rv3_link_constructed_members import string_result
    dest = b.events[i]["place"]
    if dest["projection"] or not b.reasons.get(i) or b.scratch(dest["local"]):
        return
    c = call(b, i)
    if not c or c.result != i or producer(b, c) != "vec!":
        return
    for stage, pos, read, inner, _ in elements(b, c):
        if not unique_move(b, inner, read) or not path_to(b, stage, i):
            continue
        inside = list(vec_parts(b, inner))
        if not inside or len(inside) > 3 or not all(path_to(b, x.writer, y.writer) for x, y in zip(inside, inside[1:])):
            continue
        labels = [string_result(b, x) for x in inside]
        if not all(labels):
            continue
        for t, name in anchors(b, dest["local"]):
            ref = supports(b, t, inner, read)
            if (not ref or not owner(b, t, i) or name != b.root(dest["local"])
                    or not on_site(b, i, t.m) or not on_site(b, inner, t.m)):
                continue
            ids = [n for x in inside for n in x.ids]
            hit = explain(b, t, ids, [f"{value}’s result moves into {name}[{pos}][{x.pos}]."
                                      for x, value in zip(inside, labels, strict=True)])
            if prefix(hit, ref):
                state(b, ids, [hit, ref], "string call inside nested vector element",
                      [inside[0].outer, inner, read, stage, i])


def replacement(b):
    from rv3_contact import anchors
    from rv3_transfers import using
    for old in b.kind["DropSite"]:
        e = b.events[old]
        if not e["replace"] or not b.reasons.get(old) or not e.get("normal"):
            continue
        put = only(b.peers(e["normal"], "Assignment"))
        if put is None or b.events[put]["place"] != e["place"] or b.site(old) != b.site(put):
            continue
        if e["place"]["projection"] or b.events[put]["op"] != "Use":
            continue
        read = using(b, put)
        if read is None:
            continue
        i = b.definition(read)
        if (i is None or not unique_move(b, i, read) or not path_to(b, i, old)
                or b.events[i]["type"] != b.events[put]["type"]):
            continue
        q = positional(b, i)
        if not q or q.shape["kind"] != "enum" or q.shape["arity"] != 1:
            continue
        x = member(b, q, 0)
        if not x or not (src := constructed(b, x)):
            continue
        for t, name in anchors(b, e["place"]["local"]):
            ref = owner(b, t, old)
            if not ref or name != b.root(e["place"]["local"]) or not on_site(b, put, t.m):
                continue
            ids = [*x.ids, i, read]
            hit = explain(b, t, ids, [f"Before the write, {src} moved into {q.shape['name']}.",
                                      f"The {q.shape['adt']} moves to {name}."])
            if prefix(hit, ref):
                state(b, ids, [hit, ref], "constructed replacement via variant before store", [old, put])


def tuple_in_box(b, c):
    from rv3_link_nested import argument as nested
    if c.target() != "Box::new" or c.block["callee"] != "std::boxed::Box::<T>::new" or set(c.args) != {1}:
        return
    j = c.args[1]
    i = b.definition(j)
    if i is None or not argument(b, i, j) or not unique_move(b, i, j):
        return
    q = literal(b, i)
    if (not q or q.shape["kind"] != "tuple" or q.shape["arity"] != 2
            or set(q.operands) != {0} or q.shape["constants"] != [1]):
        return
    x = member(b, q, 0)
    if not x:
        return
    value = b.events[x.writer]
    s = value.get("aggregate")
    lit = hir_literal(b, tuple(q.members[1]))
    if (not s or not lit or not value["type"].startswith("std::option::Option<")
            or s["kind"] != "enum" or s["name"] != "None" or s["arity"] != 0
            or b.source(x.writer) != "None" or inputs(b, x.writer) != {}):
        return
    k = sole(b, c.result, READS)
    parent = k is not None and call(b, k)
    if not ordinary(b, parent) or not nested(b, parent, c.result, k):
        return
    for t in b.lines[parent.written[8]]:
        ref = supports(b, t, c.result, k)
        route = endpoint(b, parent, t.m)
        if not ref or not route:
            continue
        hit = explain(b, t, [i, j], [f"(None, {lit}) moves to Box::new."])
        if prefix(hit, ref):
            state(b, [i, j], [hit, ref], "tuple containing None moved into Box argument",
                  [*x.ids, c.result, k, *route], unbound="fn")


def borrowed_static(b, c):
    from rv3_borrows import issued
    from rv3_static_access import address
    if (not c.block.get("method") or c.written[-1] != "method"
            or set(c.args) != {1} or len(c.block["arguments"]) != 1):
        return
    j = c.args[1]
    i = b.definition(j)
    if i is None or not c.argument(0):
        return
    e = b.events[j]
    w = b.events[i]
    s = w.get("aggregate")
    if (not s or s["kind"] != "array" or s["arity"] != 1 or s["constants"]
            or not e["copy_type"] or e["type"] != w["type"] or not b.v[e["place"]["local"]]["copy_type"]
            or e["place"] != w["place"] or sole(b, i, READS) != j or not path_to(b, i, j)
            or c.block["arguments"][0] != b.site(i) or list(c.argument(0)[:2]) != b.site(i)["span"]):
        return
    expr = only(x for x in b.d.hir["product_expr"] if x[4] == b.owner
                and x[:2] == c.argument(0)[:2] and x[6:] == ("array", 1))
    member0 = expr and only(x for x in b.d.hir["member_expr"] if x[4:6] == expr[4:6] and x[6] == 0)
    read = (inputs(b, i) or {}).get(0)
    if not member0 or read is None or not b.events[read]["copy_type"]:
        return
    store = b.definition(read)
    if store is None or sole(b, store, READS) != read or not path_to(b, store, read):
        return
    loan = issued(b, store)
    if loan is None or b.site(loan)["span"] != list(member0[:2]):
        return
    ev = b.events[loan]
    addr = address(b, loan)
    if not addr or ev["place"]["projection"] != ["deref"] or ev["kind"] != "Shared":
        return
    name = b.v[ev["place"]["local"]]["item_path"]
    for t in b.lines[c.written[8]]:
        ref = owner(b, t, c.result)
        if not ref or t.m.role != "arrow" or not on_site(b, c.result, t.m):
            continue
        hit = explain(b, t, [i, j], [f"{c.target()} receives [&{name}] as its receiver."])
        if prefix(hit, ref):
            state(b, [j], [hit, ref], "Copy array of static reference passed as receiver",
                  [addr[0], loan, store, read, i, c.result], unbound="arrow")


def receivers(b):
    replacement(b)
    for i in b.kind["CallResult"]:
        if b.events[i].get("callee") == "std::boxed::box_assume_init_into_vec_unsafe":
            nested_list(b, i)
            continue
        c = call(b, i)
        if ordinary(b, c) and c.result == i:
            empty_receiver(b, c)
            tuple_in_box(b, c)
            borrowed_static(b, c)


def compared_pairs(b):
    from rv3_link_assertion_pairs import comparison
    from rv3_borrows import issued
    from rv3_link_payloads import agreement
    for pack in b.kind["Assignment"]:
        if b.events[pack].get("aggregate") != dict(kind="tuple", arity=2, constants=[]):
            continue
        proof = comparison(b, pack)
        if not proof or proof[0][1] != "assert_eq":
            continue
        mac, borrowers, compare = proof
        token = mac[2][0], mac[2][0] + len("assert_eq!")
        t = only(t for t in b.lines[b.site(pack)["line"]] if t.m.role == "fn" and
                 t.m.symbols == ("assert_eq!", "") and t.m.endpoints == (None, None)
                 and t.m.line == t.m.end and not t.m.binding and token in b.d.tokens.get(t.m.handle, set()))
        if not t:
            continue
        for side, loan in zip(("left", "right"), borrowers, strict=True):
            call_result = b.definition(loan)
            if call_result is None or not path_to(b, call_result, loan):
                continue
            c = call(b, call_result)
            if not ordinary(b, c) or c.result != call_result or c.block.get("method"):
                continue
            for pos, read in c.args.items():
                i = b.definition(read)
                if i is None or not b.events[read].get("copy_type"):
                    continue
                e = b.events[i]
                if (e.get("aggregate") != dict(kind="tuple", arity=2, constants=[])
                        or erased(e["type"]) != "(&str, &str)" or not b.v[e["place"]["local"]]["copy_type"]
                        or sole(b, i, READS) != read or not path_to(b, i, read)
                        or not c.written_position(pos) or c.written_position(pos)[0] != pos
                        or not c.argument(pos-1) or list(c.argument(pos-1)[:2]) != b.site(i)["span"]
                        or c.block["arguments"][pos-1] != b.site(i)):
                    continue
                expr = only(r for r in b.d.hir["product_expr"] if r[4] == b.owner and r[6:] == ("tuple", 2)
                            and r[:2] == c.argument(pos-1)[:2])
                slots = inputs(b, i)
                if not expr or not slots or set(slots) != {0, 1}:
                    continue
                spans = {r[6]: r[:2] for r in b.d.hir["member_expr"] if r[4:6] == expr[4:6]}
                if set(spans) != {0, 1}:
                    continue
                literals, via = [], [call_result, *borrowers, pack, compare]
                for k in (0, 1):
                    piece = slots[k]
                    x = b.definition(piece)
                    text = hir_literal(b, spans[k])
                    if (x is None or not text or not b.events[piece]["copy_type"]
                            or sole(b, x, READS) != piece or not path_to(b, x, piece)):
                        break
                    ref = issued(b, x)
                    if ref is None or b.events[ref]["kind"] != "Shared":
                        break
                    src = b.events[ref]["place"]
                    val = only(b.defs[src["local"]])
                    if (val is None or src["projection"] != ["deref"] or not b.scratch(src["local"])
                            or b.v[src["local"]]["ty"] != "&str" or not b.events[val].get("constant")
                            or b.events[val]["op"] != "Use" or not path_to(b, val, x)
                            or any(b.site(j)["macros"] or tuple(b.site(j)["span"]) != spans[k]
                                   for j in (x, ref, val))):
                        break
                    literals.append(text)
                    via += [val, ref, x, piece]
                if len(literals) != 2:
                    continue
                fn = c.target()
                words = [f"For the {side} operand, {fn} receives ({', '.join(literals)}) as argument {pos}.",
                         f"assert_eq!’s {side} operand borrows {fn}’s result immutably for comparison."]
                hit = whole(b, t, [i, read, *via], words)
                if hit and agreement(t, hit) == "":
                    state(b, [i, read], [hit], "Copy reference tuple received before comparison", via, unbound="fn")


def enum_literal(b, i):
    """An imported variant can have a different written name. Require
    an ADT constructor assignment and its one HIR constant operand.
    """
    e = b.events[i]
    s = e.get("aggregate")
    if (not s or s["kind"] != "enum" or s["fields"] != ["0"] or s["arity"] != 1
            or s["constants"] != [0] or inputs(b, i) != {} or b.site(i)["macros"]
            or s["adt"] != e["type"].partition("<")[0].split("::")[-1]):
        return
    written = only(b.applications.get(tuple(b.site(i)["span"]), ()))
    if not written or written[-2:] != (1, "call") or written[4] != b.owner:
        return
    arg = only(r for r in b.d.hir["argument"] if r[4:6] == written[4:6] and r[6] == 0)
    if arg and (value := hir_literal(b, arg[:2])):
        return f"{s['adt']}::{s['name']}({value})"


def replaced_array(b):
    from rv3_overwrites import same_place, attached
    for old in b.kind["DropSite"]:
        e = b.events[old]
        if not e["replace"] or not b.reasons.get(old) or e["place"]["projection"] != ["deref"]:
            continue
        put = same_place(b, old)
        if put is None or b.events[put].get("aggregate") != dict(kind="array", arity=2, constants=[]):
            continue
        place = b.events[put]["place"]
        local = place["local"]
        if (not b.root(local) or b.v[local]["ty"] != f"std::boxed::Box<{b.events[put]['type']}>"
                or b.site(old) != b.site(put) or b.site(put)["macros"]):
            continue
        slots = inputs(b, put)
        if not slots or set(slots) != {0, 1}:
            continue
        left, right = (b.definition(slots[k]) for k in (0, 1))
        if (left is None or right is None or not unique_move(b, left, slots[0])
                or not unique_move(b, right, slots[1]) or not path_to(b, left, right)
                or not path_to(b, right, old)):
            continue
        values = [enum_literal(b, v) for v in (left, right)]
        if not all(values):
            continue
        source = only(r for r in b.d.hir["product_expr"] if r[4] == b.owner and r[6:] == ("array", 2)
                      and r[0] < b.site(left)["span"][0] < b.site(right)["span"][1] < r[1]
                      and r[2] == r[3] == b.site(put)["line"])
        if not source or {r[6]: list(r[:2]) for r in b.d.hir["member_expr"] if r[4:6] == source[4:6]} != {
                0: b.site(left)["span"], 1: b.site(right)["span"]}:
            continue
        name = "*" + b.root(local)
        for t in b.participants[local]:
            if t.m.role != "dot" or attached(b, old, t.m) != name or not (prior := owner(b, t, old)):
                continue
            # The old array's drop and its flag have to identify
            # exactly this element. No second guarded part may exist.
            drops = [b.events[n] for k in b.reasons[old] if prior in b.conclusions[k][1]
                     for n in b.conclusions[k][0] if b.events[n]["k"] == "RuntimeDrop"
                     and b.events[n]["guard"] and not b.events[n]["cleanup"]]
            one = only(drops)
            if not one or one["variant_gate"]:
                continue
            index = only(k for k in range(2) if one["place"]["projection"] == [
                "deref", {"constant_index": {"from_end": False, "min_length": 2, "offset": k}}])
            if index is None:
                continue
            ids = [left, right, slots[0], slots[1]]
            caption = f"{values[0]} and {values[1]} move into array elements 0 and 1, respectively."
            # Prove the transfer after all prior drop clauses. Include
            # the destination; never identify a different array by type.
            hit = whole(b, t, ids + [old, put],
                        [f"Rust drops the remaining initialized parts of {name} separately.",
                         f"Rust checks a drop flag before dropping ({name})[{index}].",
                         caption, f"This assignment writes a new value to {name}."],
                        [f"Initialized parts of {name} dropped.", f"({name})[{index}] dropped if its flag is set.",
                         caption, f"{name} is written here."])
            if hit:
                state(b, ids, [hit],
                      "new array elements after existing flagged drop", [old, put])
