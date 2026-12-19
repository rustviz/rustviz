"""Consuming a callable, moving a mutable reference or passing a whole value.

Follow the unique Use to the actual call operand. The source dot must
describe loss of that binding on the selected path. A separate arrow
must say what took its place, including the receiver for a FnOnce call.
"""
from rv3_arguments import missing_condition_lane, sole, targets
from rv3_borrows import erased, mut_required
from rv3_boundaries import related_input
from rv3_calls import call
from rv3_contact import anchors, column, on_site, qualifier, ref_kind, resolved_use
from rv3_link_payloads import agreement
from rv3_observe import READS, only, quote
from rv3_paths import outcomes
from rv3_results import parameter
from rv3_transfers import noncopy, using


def passage(b, i):
    n = using(b, i)
    if n is None:
        return
    e = b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    stage = b.events[i]
    site = b.site(i)
    if (not b.root(l) or e["place"]["projection"] or e["fields"] or stage["fields"]
            or v["guard_ref"] or v["copy_type"] or not noncopy(e)
            or erased(e["type"]) != v["ty"] or ref_kind(v) == "immutable"
            or site["macros"] or site["span"] != site["callsite"]
            or site["lowering"] or not resolved_use(b, l, site["span"], True)):
        return
    a = sole(b, i, READS)
    if a is None:
        return
    moved = b.events[a]
    temp = b.v[stage["place"]["local"]]
    if (moved["op"] != "Call" or not noncopy(moved) or moved["fields"] or temp["copy_type"]
            or b.definition(a) != i or erased(stage["type"]) != v["ty"] or temp["ty"] != v["ty"]
            or erased(moved["type"]) != v["ty"] or ref_kind(temp) != ref_kind(v)):
        return
    c = call(b, a)
    slot = moved["ordinal"]
    if (not c or not c.written or not slot or c.args.get(slot) != a
            or c.block.get("call_source") != "Normal" or c.block["arguments"][slot-1] != site
            or c.site["macros"] or c.site["lowering"] or c.site["span"] != c.site["callsite"]):
        return
    return n, a, l, c


def once(b, c, n, a):
    """The callable is consumed in slot 1. Slot 2 packs the user arguments."""
    if (b.events[c.result].get("callable") != "FnOnce" or not c.block["method"]
            or c.block["callee"] != "std::ops::FnOnce::call_once" or c.written[-1] != "call"
            or set(c.args) != {1, 2} or c.args[1] != a or c.block["arguments"][1] != c.site
            or list(c.written[6:8]) != b.site(n)["span"]):
        return
    arg = c.args[2]
    i = b.definition(arg)
    if i is None or b.site(i) != c.site:
        return
    w = b.events[i]
    pack = w.get("aggregate")
    val = b.events[arg]
    if (w.get("op") != "Aggregate" or not pack or pack["kind"] != "tuple"
            or pack["arity"] != c.written[-2] or val["k"] != "Move" or not val["move_out"]
            or erased(val["type"]) != erased(w["type"]) or sole(b, i) != arg):
        return
    l = b.events[n]["place"]["local"]
    if c.target() != b.root(l):
        return
    closure = b.v[l]["ty"].startswith("{closure@")
    return "the closure call" if closure else "the FnOnce call", [i, arg]


def match_arm(b, n, *, local=False):
    """A switch on a Boolean input can have a span covering 'match x'.

    Locate the one use of that parameter and the literal pattern of
    this arm. Require the exact tested operand, not an earlier assignment
    to a variable with the same spelling.
    """
    for kind, val, k, to, _ in outcomes(b, b.events[n]["at"][0]):
        if kind != "bool":
            continue
        block = b.blocks[k]
        q = only(b.peers(block["end"], READS))
        if q is None:
            continue
        e = b.events[q]
        p = e["place"]
        l = p["local"]
        site = b.site(q)
        binding = b.v[l]["arg"] and not b.defs[l]
        if local and b.v[l]["user"] and (init := only(b.defs[l])) is not None:
            binding = (b.events[init]["place"] == p and b.events[init].get("type") == "bool"
                       and b.reaches(init, q))
        if (p != block["tested"] or p["projection"] or e["ordinal"] or e["op"] != "SwitchInt"
                or e["k"] != "Copy" or not e["copy_type"] or e["move_out"] or e["type"] != "bool"
                or not binding or not b.root(l) or site["macros"]
                or b.v[l]["ty"] != "bool" or site["callsite"] != site["span"]):
            continue
        a, z = site["span"]
        x, y = b.site(n)["span"]
        leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[7] == a
                   and h[-1] == "match" and h[0] <= x < y <= h[1])
        if (not leg or b.d.source[leg[11]:leg[12]].decode() != str(val).lower()
                or not resolved_use(b, l, site["span"], False)
                or b.source(q).split() != ["match", b.root(l)]):
            continue
        yield "When " + b.root(l) + " is " + str(val).lower() + ", ", q


def source(b, n, t, src, into, path, context):
    e = b.events[n]
    last = only(b.peers(e["at"], "ReferenceLastUse", e["place"]))
    previous = (last is not None and b.v[e["place"]["local"]]["ref"]
                and not b.events[last]["also_defines"] and related_input(b, last) == [n])
    for item in ("value", "resource"):
        if item == "resource" and not e["repr"]["glue"]:
            continue
        stem = src + "’s " + item + " has moved" + into + "."
        for full, short in (("", ""), (" until you assign it a new value", " until reassigned"),
                            (" until reassignment", " until reassigned")):
            if full and not mut_required(b, t.m, e["place"]):
                continue
            first = [quote(stem), quote("You can’t use " + src + full + ".")]
            second = [quote(src + " moved" + into + "."), quote("Unusable" + short + ".")]
            hit = t.match(first, second, context=context)
            if agreement(t, hit) == path:
                return hit, []
            if previous and path:
                intro = "[Tt]his is the last direct use of the reference in " + quote(src + ".")
                brief = "[Ll]ast direct use of " + quote(src + ".")
                hit = t.match([intro, *first], [brief, *second], context=context)
                if agreement(t, hit) == path:
                    return hit, [last]


def linked(b, n, c, l, m, symbol, receiver):
    """Link the printed call and the arrow to this HIR use and argument."""
    src = column(b, l, m, 0)
    if (not src or m.role != "arrow" or m.line != m.end or not on_site(b, n, m)
            or not on_site(b, c.result, m) or m.symbols[0].partition("@")[0] != src
            or m.endpoints[1] not in ((None, m.endpoints[0]) if receiver else (None,))):
        return
    if m.symbols[1] != symbol and (receiver or m.symbols[1] != c.target()
                                   or symbol != c.function or c.target() not in c.names()):
        return
    handle = m.endpoints[0]
    key = b.binding(m, handle)
    span = tuple(b.site(n)["span"])
    if (span not in b.d.tokens.get(handle, ())
            or not only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == span
                        and h[5:7] == (key.start, key.stop) and h[-1] == key.name)):
        return
    glyph = only(t.m for t in b.overlays[0, l] if t.m.role == "fn" and t.m.endpoints == m.endpoints
                 and t.m.line == m.line == t.m.end and t.m.lane == m.lane and t.m.symbols == m.symbols)
    if glyph:
        if receiver:
            if glyph.words == [symbol, symbol]:
                return src
        else:
            # This is the token link, not the transfer sentence. Some
            # glyphs also describe another effect of the same call.
            tokens = b.d.tokens.get(glyph.handle, ())
            if (c.written[6:8] in tokens and c.written[8] == m.line
                    and all(m.symbols[1] in text for text in glyph.words)):
                return src


def destinations(b, c, slot, n):
    """An ordinal has to identify the same argument in HIR and MIR."""
    pos = c.argument(slot - 1)
    if not pos or list(pos[:2]) != b.site(n)["span"] or c.written[-2] != len(c.block["arguments"]):
        return
    for dst, fn, other in targets(b, c, slot, n):
        if not fn or other or fn not in c.names():
            continue
        if dst == fn:
            yield fn, dst
            # Method slots count the implicit receiver. A printed
            # argument number must be a written argument's ordinal.
            if c.written[-1] == "call" and c.written[-2] > 1:
                yield fn, "argument " + str(slot) + " of " + fn
            if c.written[-1] == "method" and (number := c.written_position(slot)) and number[1] > 1:
                yield fn, f"argument {number[0]} of {fn}"
        else:
            name = parameter(c, slot)
            if not name or dst != name + " in " + fn:
                continue
            body = only(q for q in b.d.bodies.values() if q["name"] == c.block["callee"])
            formal = only(x for x in body["vars"][slot]["names"] if x["name"] == name)
            if (formal and formal["place"] == dict(local=slot, projection=[])
                    and only(k for k in range(1, c.written[-2] + 1) if parameter(c, k) == name) == slot):
                yield fn, dst


def carriers(b, i, n, a, l, c, symbol, goal, extra):
    receiver = bool(extra)
    ordinary = qualifier(b, n)
    selected = dict(match_arm(b, n))

    def context(m, seq, k, width):
        if seq[k][0] in selected:
            return not any(p for p, _ in seq[k+1:k+width])
        return ordinary(m, seq, k, width)

    for arrow in b.overlays[0, l]:
        m = arrow.m
        src = linked(b, n, c, l, m, symbol, receiver)
        if not src:
            continue
        kind = ref_kind(b.v[l])
        part = "the mutable reference in " if kind == "mutable" else ""
        tail = quote(src + " to " + goal + ".")
        hit = arrow.match("[Mm]ove from " + part + tail, "[Mm]ove from " + tail, context=context)
        path = agreement(arrow, hit)
        if path is None or path == "On this path, " and not m.lane:
            continue
        for dot, label in anchors(b, l):
            d = dot.m
            if (label != src or d.handle != m.endpoints[0] or d.endpoints != (d.handle, None)
                    or d.line != d.end or d.line != m.line or not on_site(b, n, d)
                    or d.binding != b.binding(m, m.endpoints[0]) or missing_condition_lane(b, n, d)):
                continue
            result = source(b, n, dot, src, "" if receiver else " into " + symbol, path, context)
            if not result or path == "On this path, " and d.lane != m.lane:
                continue
            loss, previous = result
            if receiver:
                reason = "consumed receiver of FnOnce"
            elif kind:
                reason = "mutable reference moved into call"
            else:
                reason = "whole value consumed in named call"
            b.record([n, i, a], [hit, loss], reason, via=[c.result, *extra, *previous, selected.get(path)])
            return True


def consumed(b):
    for i in b.kind["Assignment"]:
        if b.events[i].get("op") != "Use" or not b.scratch(b.events[i]["place"]["local"]):
            continue
        chain = passage(b, i)
        if not chain:
            continue
        n, a, l, c = chain
        if all(b.rows[u]["rule"] or b.reasons[u] for u in (i, n, a)):
            continue
        if b.events[c.result].get("callable"):
            if pair := once(b, c, n, a):
                carriers(b, i, n, a, l, c, c.target(), *pair)
        else:
            for fn, dst in destinations(b, c, b.events[a]["ordinal"], n):
                if carriers(b, i, n, a, l, c, fn, dst, []):
                    break
