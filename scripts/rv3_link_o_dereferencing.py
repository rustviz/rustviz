"""The input loan of an overloaded Deref or DerefMut.

An explicit star, an adjustment and the receiver of a later method
have different receipts. Only the input is at issue here. Its place
precedes the dereference and is distinct from the returned reference.
"""
from collections import defaultdict
from html import unescape

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_link_address import formal, reaches_call
from rv3_link_deref import Coercion, consumer, includes
from rv3_link_issuance import paired, reference, subject, unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import combined
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only, quote, statement
from rv3_paths import written_row
from rv3_words import clauses


def receiver(b, n):
    result = b.events[n]
    if result.get("callee") not in ("std::ops::Deref::deref", "std::ops::DerefMut::deref_mut"):
        return
    c = call(b, n)
    mut = result["callee"] == "std::ops::DerefMut::deref_mut"
    if (not c or c.result != n or c.block.get("call_source") != "OverloadedOperator"
            or not c.block.get("method") or c.block["cleanup"] or not c.block["real"]
            or result["arity"] != 1 or result.get("callable") or set(c.args) != {1}
            or c.site["macros"] or c.site["lowering"] or c.site["span"] != c.site["callsite"]
            or only(dst for dst in c.block["targets"] if not b.blocks[dst[0]]["cleanup"]) != result["successor"]):
        return
    m = c.args[1]
    move = b.events[m]
    a = b.definition(m)
    if (a is None or sole(b, a) != m or move["k"] != "Move" or move["place"]["projection"]
            or move["fields"] or not move["move_out"] or move["copy_type"] == mut
            or move["type"] != b.events[a]["type"] or b.site(m) != c.site):
        return
    i = issued(b, a)
    if i is None or reference(b, i) != a or b.events[i]["k"] != "Borrow":
        return
    e = b.events[i]
    l = e["place"]["local"]
    site = b.site(i)
    if (not b.root(l) or b.v[l]["guard_ref"] or b.rows[i]["lane"] != "normal"
            or e["kind"] != ("Mut { kind: Default }" if mut else "Shared")
            or site != b.site(a) or site != c.block["arguments"][0] or site["macros"] or site["lowering"]
            or site["span"] != site["callsite"] or written_row(b, i) != written_row(b, n)
            or not reaches_call(b, i, c) or not includes(b, i, n) or contrary(b, i)):
        return
    r = result["place"]["local"]
    v = b.v[r]
    prefix = "&mut " if mut else "&"
    src = erased(move["type"])
    if (result["place"]["projection"] or not b.scratch(r) or not v["ref"]
            or v["immutable_ref"] == mut or v["copy_type"] == mut or v["source"] != c.site
            or only(j for j in b.defs[r] if not b.events[j]["place"]["projection"]) != n
            or erased(result["type"]) != v["ty"] or not v["ty"].startswith(prefix)
            or not src.startswith(prefix) or result["fields"]):
        return
    dest = v["ty"][len(prefix):]
    ty = src[len(prefix):]
    if not dest or not ty or not mut and dest.startswith("mut "):
        return
    known = {f"std::cell::RefMut<'_, {dest}>"}
    if not mut:
        known.update({f"std::cell::Ref<'_, {dest}>", f"std::rc::Rc<{dest}>",
                      f"std::mem::ManuallyDrop<{dest}>"})
        if dest == "str":
            known.add("std::string::String")
    if dest.startswith("[") and dest.endswith("]"):
        known.add(f"std::vec::Vec<{dest[1:-1]}>")
    if ty in known:
        return Coercion(i, a, (), m, n, dest, mut)


def syntax(b, q):
    """Locate the operator or the implicit adjustment of this HIR use."""
    a, z = b.site(q.first)["span"]
    x, y = b.site(q.result)["span"]
    if b.events[q.store]["auto_ref"]:
        if x + 1 == a < z == y and b.d.source[x:a] == b"*":
            return "star"
        return
    if (a, z) == (x, y):
        if q.target == "str" and b.events[q.first]["place"]["projection"] == ["deref"]:
            return "adjustment"
        return
    if x != a or y <= z:
        return
    field = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == (x, y) and h[6:8] == (a, z))
    if field:
        j = sole(b, q.result, {"Reservation" if q.mutable else "Borrow"})
        if (j is not None and b.site(j) == b.site(q.result) and isinstance(field[-1], int)
                and b.events[j]["place"]["projection"] == ["deref", {"field": field[-1]}]
                and b.events[j]["fields"] == [str(field[-1])]):
            return "field"
        return
    app = only(h for h in b.d.hir["application"] if h[4] == b.owner and h[:2] == (x, y)
               and h[-1] == "method" and z < h[6] < h[7] <= y)
    if app and only(h for h in b.d.hir["argument"] if h[:2] == (a, z) and h[4:] == (*app[4:6], 0)):
        return "receiver"


def direct(b, hit):
    """The sentence itself is carried by the lender dot."""
    t = b.by_target[hit[0]]
    node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == t.m.id)
    if (node is None or node.tag.rsplit("}", 1)[-1] != "circle" or node.get("data-hash") != t.m.handle
            or b.d.physical.get(int(node.get("data-rv-line", 0))) != t.m.line):
        return False
    for key, seq, (j, size) in zip(("text", "brief"), t.words, hit[1:], strict=True):
        text = unescape(node.get("data-tooltip-" + key, ""))
        if size != 1 or [statement(w) for w in clauses(text)].count(seq[j]) != 1:
            return False
    return True


def method(b, q):
    """If the title names a method, also trace its exact receiver."""
    use = consumer(b, q)
    if not use:
        return
    c, pos, via = use
    if (pos != 1 or not q.mutable or not c.written or c.written[-1] != "method"
            or c.target() != c.function or not c.block.get("method")
            or c.block.get("call_source") != "Normal" or c.site != b.site(q.result)
            or c.block["arguments"][0] != b.site(q.first) or c.block["cleanup"] or not c.block["real"]
            or not all(b.rows[j]["rule"] == "C8" for j in via)):
        return
    fn = c.block["callee"]
    if ((q.target.startswith("std::vec::Vec<") and fn == "std::vec::Vec::<T, A>::push")
            or q.target.startswith("[") and fn in {"core::slice::<impl [T]>::get_mut",
                                                   "std::slice::<impl [T]>::sort_by_key"}):
        return c.function, [*via, c.result]


def exact(b, i, m):
    # The column can contain a shadowing suffix. Compare the program
    # spelling with the HIR binding and the MIR field sequence instead.
    return b.source(i) == ".".join([m.binding.name, *b.events[i]["fields"]])


def receipt(b, q, form):
    i = q.first
    e = b.events[i]
    l = e["place"]["local"]
    verb = "reborrow" if e["loan"] is None else "borrow"
    kind, how = ("[Mm]utable", "mutably") if q.mutable else ("[Ii]mmutable", "immutably")
    for t in b.participants[l]:
        m = t.m
        if (not (name := subject(b, i, m)) or not binding(b, m.binding, l) or not anchored(b, m)
                or b.d.stroke_lanes.get(m.id, m.lane) != m.lane or not dot(b, i, m)
                or not dot(b, q.result, m) or not exact(b, i, m)):
            continue
        if form == "star":
            desc = brief = " for *" + name
        else:
            desc, brief = " to dereference it", " for dereferencing"
        full = quote(f"Rust {verb}s {name} {how}{desc}.")
        short = kind + quote(f" {verb} of {name}{brief}.")
        hit = paired(b, i, t, full, short)
        if agreement(t, hit) not in (None, "On this path, ") and (direct(b, hit) or combined(b, hit)):
            yield hit, form, [sole(b, q.result)] if form == "field" else []
        if form == "receiver" and (tail := method(b, q)):
            fn, via = tail
            full = quote(f"{fn} borrows {name} mutably.")
            short = kind + quote(f" borrow of {name} for {fn}.")
            hit = paired(b, i, t, full, short)
            if agreement(t, hit) not in (None, "On this path, ") and direct(b, hit):
                yield hit, "method", via


def arguments(b, group):
    """Two implicit String adjustments on one dot require both formals."""
    if len(group) != 2 or {pos for _, _, pos, _ in group} != {1, 2}:
        return
    slots = sorted(group, key=lambda v: v[2])
    c = slots[0][1]
    if (not c.written or c.written[-1] != "call" or c.block.get("method")
            or c.block.get("call_source") != "Normal" or set(c.args) != {1, 2}
            or c.target() != c.function or c.site["macros"]):
        return
    ix = [q.first for q, *_ in slots]
    e, other = (b.events[j] for j in ix)
    if e["place"] != other["place"] or e["at"] == other["at"] or not b.reaches(*ix):
        return
    via = [c.result]
    dests = []
    for q, _, pos, steps in slots:
        name = formal(b, c, pos)
        arg = c.block["arguments"][pos - 1]
        if (not name or name in dests or arg != b.site(q.first)
                or not only(h for h in b.d.hir["argument"] if list(h[:2]) == arg["span"]
                            and h[4:] == (*c.written[4:6], pos - 1))):
            return
        dests.append(name)
        via.extend([*q.steps()[1:], *steps])
    if not c.written[7] < b.site(ix[0])["span"][0] < b.site(ix[0])["span"][1] < b.site(ix[1])["span"][0]:
        return
    l = e["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        label = subject(b, ix[0], m)
        if (not label or not label.startswith("*") or subject(b, ix[1], m) != label
                or not binding(b, m.binding, l) or not anchored(b, m)
                or any(not exact(b, i, m) or not unique_path(b, i, m, "", distinguished=ix) for i in ix)
                or any(not dot(b, n, m) for q, *_ in slots for n in q.steps())):
            continue
        full, short = [], []
        for name in dests:
            dest = f"{name} in {c.function}"
            full.extend([quote(f"Rust reborrows {label} immutably to dereference it."),
                         quote(f"{dest} receives an immutable reborrow of the str reached through {label}.")])
            short.extend([quote(f"Immutable reborrow of {label} for dereferencing."),
                          quote(f"Immutable reborrow of the str reached through {label} for {dest}.")])
        hit = t.match(full, short)
        if (not hit or any(len(seq) != 4 or any(p for p, _ in seq) for seq in t.words)
                or not combined(b, (t.target, [1, 1], [1, 1]))):
            continue
        # The entire four-clause sequence must be on that same glyph.
        glyph = only(u.m for u in b.lines[m.line] if u.m.role == "call" and u.m.handle == m.handle)
        node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == glyph.id)
        if all(list(clauses(unescape(node.get("data-tooltip-" + key, "")))) == [w for _, w in seq]
               for key, seq in zip(("text", "brief"), t.words, strict=True)):
            yield ix, hit, via


def run(b):
    pairs = defaultdict(list)
    for n in b.kind["CallResult"]:
        q = receiver(b, n)
        if not q or b.rows[q.first]["rule"] or b.reasons[q.first] or not (form := syntax(b, q)):
            continue
        if form == "adjustment" and b.events[q.first]["loan"] is None and (u := consumer(b, q)):
            pairs[u[0].result].append((q, *u))
        found = only(receipt(b, q, form))
        if found:
            hit, mode, via = found
            b.record([q.first], [hit], "Deref input loan for " + mode, via=[*q.steps()[1:], *via])
    for group in pairs.values():
        proof = only(arguments(b, group))
        if proof:
            ix, hit, via = proof
            if not any(b.reasons[i] for i in ix):
                b.record(ix, [hit], "Deref input loans for separate arguments", via=via)
