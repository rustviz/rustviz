"""The concrete Box returned by Box::new is converted to a boxed trait object.

For a tail expression we follow the trait object into the return slot to
verify its destination. The extra lifetime adjustment on the already
boxed trait object is separate from the conversion described here.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, resolved_use
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_transfers import noncopy, using


BOX = "std::boxed::Box<"


def construction(b, i):
    c = call(b, i)
    e = b.events[i]
    l = e["place"]["local"]
    if (not ordinary(b, c) or c.result != i or e["callee"] != "std::boxed::Box::<T>::new"
            or e["arity"] != 1 or c.target() != "Box::new" or c.block.get("method") or c.written[-1] != "call"
            or c.site["lowering"] or e["place"]["projection"] or e["fields"] or not b.scratch(l)
            or b.v[l]["source"] != c.site or b.v[l]["ty"] != erased(e["type"])
            or not b.v[l]["needs_drop"] or b.v[l]["copy_type"] or not e["repr"]["glue"]
            or not e["type"].startswith(BOX) or e["type"].startswith((BOX + "dyn ", BOX + "(dyn "))):
        return
    # These captions are unconditional and tied to a single occurrence.
    if any(h[4] == b.owner and h[0] <= c.written[0] < c.written[1] <= h[1]
           for h in b.d.hir["leg"] + b.d.hir["cycle"]):
        return
    arg = c.argument(0)
    operand = c.block["arguments"][0]
    if (not arg or operand["macros"] or not operand["span"] == operand["callsite"] == list(arg[:2])
            or not c.written[7] < arg[0] < arg[1] < c.written[1]):
        return
    if c.args:
        if set(c.args) != {1} or c.written_position(1) != (1, 1):
            return
        n = c.args[1]
        move = b.events[n]
        j = b.definition(n)
        v = b.v[move["place"]["local"]]
        if (move["k"] != "Move" or not move["move_out"] or b.site(n) != c.site
                or move["fields"] or move["place"]["projection"]
                or j is None or sole(b, j) != n or not path_to(b, j, n)
                or not b.site(j) == v["source"] == operand or b.events[j]["type"] != move["type"]
                or move["copy_type"] != v["copy_type"] or erased(move["type"]) != v["ty"]
                or erased(e["type"]) != BOX + v["ty"] + ">"):
            return
        if v.get("closure") is not None or move["copy_type"]:
            shape = b.events[j].get("aggregate")
            if (not shape or shape["kind"] != "closure" or v.get("closure") != shape["owner"]
                    or not only(h for h in b.d.hir["closure"] if h == arg[:4])):
                return
    elif (not only(r for r in b.d.hir["literal"] if r[:5] == arg[:5])
                or not b.d.source[slice(*arg[:2])].isdigit() or e["type"] != BOX + "i32>"):
        return
    return c


def conversion(b, i):
    n = sole(b, i)
    if n is None or b.definition(n) != i or not path_to(b, i, n):
        return
    e, move = b.events[i], b.events[n]
    a = only(b.peers(move["at"], "Assignment"))
    if (a is None or not noncopy(move) or move["op"] != "Cast" or move["ordinal"] != 0
            or move["fields"] or move["place"] != e["place"] or move["type"] != e["type"]):
        return
    w = b.events[a]
    l = w["place"]["local"]
    v = b.v[l]
    ty = v["ty"]
    if (w["op"] != "Cast" or w["place"]["projection"] or w["fields"] or w["unsize_slice"]
            or w["successor"] is not None or w["aggregate"] or not w["repr"] == move["repr"] == e["repr"]
            or v["copy_type"] or not v["needs_drop"] or not ty.startswith(BOX + "dyn ") or not ty.endswith(">")
            or erased(w["type"]) != BOX + "(" + ty[len(BOX):-1] + " + '_)>"
            or not b.site(i) == b.site(n) == b.site(a)):
        return
    return n, a, l


def local(b, c, a, l):
    if (not b.root(l) or b.v[l]["guard_ref"]
            or only(i for i in b.defs[l] if b.site(i)["line"] == c.site["line"]) != a):
        return
    for t, name in anchors(b, l):
        m = t.m
        h = initializer(b, a, m.binding)
        if (not h or h[:4] != c.written[:4] or not dot(b, a, m) or not anchored(b, m)
                or m.symbols != (name, "") or not on_site(b, c.result, m)):
            continue
        title = "the result of Box::new to a boxed trait object for " + name + "."
        hit = t.match([quote(name + " now holds a Box."), quote("This converts " + title)],
                      [quote(name + " holds a Box."), quote("Convert " + title)],
                      context=qualifier(b, a))
        if hit:
            yield hit, []


def glyph(b, c, m):
    if (m.role != "fn" or m.binding or m.column or m.line != m.end or not on_site(b, c.result, m)
            or c.written[6:8] not in b.d.tokens.get(m.handle, ())
            or only(h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == m.line
                    and h[6:8] in b.d.tokens[m.handle]) != c.written):
        return
    if not c.args:
        if m.symbols == ("Box::new", "") and m.endpoints == (None, None):
            return []
        return
    n = c.args[1]
    slot = b.definition(n)
    if slot is None or sole(b, slot) != n or not path_to(b, slot, n):
        return
    read = using(b, slot)
    if read is None:
        return
    e = b.events[read]
    l = e["place"]["local"]
    src = column(b, l, m, 0)
    span = list(c.argument(0)[:2])
    if (not src or m.symbols != (src, "Box::new") or m.endpoints[1] is not None or e["place"]["projection"]
            or not noncopy(e) or e["fields"] or not resolved_use(b, l, span, True)
            or not e["type"] == b.events[slot]["type"] == b.events[n]["type"]
            or not b.site(read) == b.site(slot) == c.block["arguments"][0]):
        return
    return [read, slot, n]


def returned(b, c, a, l):
    if (not b.scratch(l) or b.raw["kind"] != "Fn" or b.v[l]["source"] != c.site
            or not only(r for r in b.d.hir["tail"] if r == c.written[:4])):
        return
    move = conversion(b, a)
    if not move:
        return
    n, put, dest = move
    if (dest != 0 or only(b.defs[0]) != put or b.v[0]["ty"] != b.v[l]["ty"]
            or b.events[put]["type"] == b.events[a]["type"]):
        return
    phrase = "the result of Box::new to a boxed trait object for the return value."
    for t in b.lines[c.site["line"]]:
        via = glyph(b, c, t.m)
        if via is None:
            continue
        hit = t.match(quote("This converts " + phrase), quote("Convert " + phrase), context=qualifier(b, a))
        if hit:
            yield hit, [*via, n, put]


def boxed_objects(b):
    for i in b.kind["CallResult"]:
        if b.events[i]["callee"] != "std::boxed::Box::<T>::new":
            continue
        c = construction(b, i)
        path = conversion(b, i) if c else None
        if not path:
            continue
        n, a, l = path
        caption = local if b.root(l) else returned
        result = only(caption(b, c, a, l))
        if result:
            hit, via = result
            b.record([i, n, a], [hit], "Box::new result converted to a boxed trait object",
                     via=via, unbound="fn" if not c.args and not b.root(l) else None)
