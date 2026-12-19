"""A len receiver in a returned or immediately invoked closure, or a Box capture.

Join the DefId on the constructor to the closure body and its hidden
argument. The public return slot can be an opaque impl Fn. In that case
check the signature at the tail expression and require the moved
environment operand and its later use to be shown together.
"""
from rv3_borrows import erased
from rv3_captures import closure_at, field_binding
from rv3_contact import column, on_site, qualifier, resolved_use
from rv3_link_capture_methods import placed, proof, resolve
from rv3_link_captured import capture, construction, method
from rv3_link_payloads import agreement
from rv3_observe import Body, only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy


def constructor(b, a):
    if (b.raw["kind"] != "Closure" or a.body != b.owner or a.raw["kind"] != "Fn"
            or not b.v[1]["arg"] or not b.v[1]["immutable_ref"] or not b.v[1]["ref"]
            or not b.v[1]["ty"].startswith("&{closure@") or b.raw["source"]["macros"]
            or b.raw["source"]["span"] != b.raw["source"]["callsite"]):
        return
    i = only(n for n in a.kind["Assignment"] if closure_at(a.events[n]) == b.body)
    if i is None or only(parent for parent, raw in b.d.bodies.items()
                         for e in raw["events"] if closure_at(e) == b.body) != a.body:
        return
    e = a.events[i]
    site = a.site(i)
    if site["macros"] or site["span"] != site["callsite"] or e["place"]["projection"]:
        return
    start, end = site["span"]
    left, right = b.raw["source"]["span"]
    body = only(h for h in b.d.hir["body"] if h[4] == b.body)
    enclosing = only(h for h in b.d.hir["body"] if h[4] == a.body)
    h = only(h for h in b.d.hir["closure"] if h[:2] == (start, end))
    if (not body or not enclosing or not h or h[2] != h[3] or h[2] != site["line"]
            or not enclosing[0] < start <= left < right <= body[0] < body[1] <= end < enclosing[1]):
        return
    operands = inputs(a, i)
    if (not operands or set(operands) != set(range(e["aggregate"]["arity"]))
            or any(a.site(n) != site or a.events[n]["ordinal"] != pos for pos, n in operands.items())):
        return
    built = a, i, operands
    src = b.d.source
    l = e["place"]["local"]
    if not l:
        if (not src[left:right].startswith(b"move |") or not src[left:right].endswith(b"|")
                or left != start or body[1] != end or src[end:enclosing[1]].strip() != b"}"
                or len(b.v) < 3 or [k for k, v in enumerate(b.v) if v["arg"]] != [1, 2]
                or not a.v[0]["ty"] == erased(e["type"]) == "impl Fn("+b.v[2]["ty"]+") -> "+b.v[0]["ty"]
                or only(a.defs[0]) != i):
            return
        return "tail", built
    if not a.v[l]["ty"] == erased(e["type"]) == b.v[1]["ty"][1:]:
        return
    if (left == start+1 and body[1]+1 == end and src[start:left] == b"(" and src[body[1]:end] == b")"
            and src[left:right] == b"||" and src[end:end+2] == b"()" and a.scratch(l)):
        return "immediate", built
    if left == start and body[1] == end and src[left:right] == b"||" and construction(b):
        return "box", built


def boxed(b, j, built):
    """The environment takes &*b, not ownership of the box."""
    a, i, operands = built
    if set(operands) != {0}:
        return
    key = field_binding(b.d, b.raw, 0, a.body)
    if not key or not key[2] or not a.v[key[0].local]["ty"].startswith("std::boxed::Box<"):
        return
    f = capture(a, i, operands[0], key, creation=True)
    if (not f or not f.through or not f.immutable or not f.by_ref or f.place != b.events[j]["place"]
            or b.events[j]["fields"] != [None] or not resolved_use(a, f.binding.local, b.site(j)["span"], True)
            or b.site(j)["macros"] or b.site(j)["span"] != b.site(j)["callsite"]):
        return
    data = method(b, f, j)
    if data and not data[2]:
        return f, None, *data


def attest(b, a, *, outer=False):
    info = constructor(b, a)
    if not info:
        return
    form, built = info
    for j in b.kind["Borrow"]:
        e = b.events[j]
        if e["place"]["local"] != 1 or e["kind"] != "Shared":
            continue
        data = boxed(b, j, built) if form == "box" else resolve(b, j, built)
        if not data:
            continue
        f, member, c, ids, behind = data
        if (member or behind or c.function != "len" or c.block["callee"] not in (
                "std::string::String::len", "std::vec::Vec::<T, A>::len")
                or c.block["arguments"] != [b.site(j)] or set(c.args) != {1}
                or erased(b.events[c.result]["type"]) != "usize" or b.events[ids[2]]["ordinal"] != 1
                or f.by_ref != (form != "tail") or e["place"] != f.place or not c.argument(0)
                or c.argument(0)[:2] != tuple(b.site(j)["span"])
                or only(h for h in b.d.hir["application"] if h[4] == a.body and h[8] == c.written[8]
                        and h[-1] == "method" and b.d.source[h[6]:h[7]] == b"len") != c.written):
            continue
        key = f.binding
        t = only(t for t in a.participants[key.local] if placed(b, t, f, ids))
        if (not t or column(a, key.local, t.m) != key.name
                or tuple(b.site(j)["span"]) not in a.d.tokens[t.m.handle]):
            continue
        if (t.m.symbols[1] or t.m.symbols[0].partition("@")[0] != key.name
                or (key.start, key.stop) not in b.d.tokens[t.m.handle]
                or not only(u for u in b.d.hir["use"] if u[4] == a.body and u[:2] == c.argument(0)[:2]
                            and u[5:7] == (key.start, key.stop) and u[-1] == key.name)):
            continue
        if not outer:
            hit = only(proof(b, j, *data))
            if hit and hit[0] == t.target:
                yield f, c, ids, hit
        elif form == "tail":
            s = key.name
            if (not noncopy(a.events[f.operand]) or f.ty != "std::string::String"
                    or not a.events[f.operand]["repr"]["glue"] or not on_site(a, f.operand, t.m)
                    or only(n for n in a.kind["Move"] if a.events[n]["place"]["local"] == key.local
                            and written_row(a, n) == t.m.line) != f.operand):
                continue
            loss = t.match([quote(s+"’s resource has moved."), quote("You can’t use "+s+".")],
                           [quote(s+" moved."), quote("Unusable.")], context=qualifier(a, f.operand))
            # Cite the loss only. The two explicitly scoped sentences
            # about len prove the inner body, never the move in its parent.
            if (agreement(t, loss) == "" and all(k == 0 for k, _ in loss[1:])
                    and all(not seq[1][0] for seq in t.words)):
                yield f, c, ids, loss


def enclosed_lengths(b):
    if b.raw["kind"] == "Closure":
        a = Body(b.d, b.d.bodies[b.owner], b.target)
        for f, c, ids, hit in attest(b, a):
            j, w, n, end = ids
            if all(not b.rows[k]["rule"] and not b.reasons[k] for k in (w, n)):
                b.record([w, n], [hit], "len receives an environment field by reference",
                         capture=f.binding, via=[j, c.result, end])
    if b.raw["kind"] == "Fn" and b.v[0]["ty"].startswith("impl Fn("):
        for i in b.kind["Assignment"]:
            o = closure_at(b.events[i])
            if not o or o not in b.d.bodies or b.events[i]["place"]["local"] != 0:
                continue
            inner = Body(b.d, b.d.bodies[o], b.target)
            for f, _, _, loss in attest(inner, b, outer=True):
                n = f.operand
                if loss and f.creation == i and not b.rows[n]["rule"] and not b.reasons[n]:
                    b.record([n], [loss], "String moved at creation of a returned closure", via=[i])
