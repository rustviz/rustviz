"""The source dot can name the destination of a move into a for loop."""
from rv3_borrows import erased, mut_required
from rv3_contact import access_name, anchors, on_site, qualifier, resolved_use
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import loop_result, outcomes
from rv3_transfers import noncopy


def on_path(b, i, dot, name, long, short):
    # A folded reference dot may state the guard once, on the immediately
    # preceding last use of this very binding. Cite it as part of the
    # path, without crediting a separate LastUse occurrence.
    cases = outcomes(b, b.events[i]["at"][0])
    needs = any(case[1] != "None" or loop_result(b, case) is None for case in cases)
    hit = dot.match(long, short, context=qualifier(b, i, distinguish=needs))
    if not hit and needs and b.v[b.events[i]["place"]["local"]]["ref"]:
        hit = dot.match([quote("this is the last direct use of the reference in " + name + "."), *long],
                        [quote("last direct use of " + name + "."), *short],
                        context=qualifier(b, i, distinguish=True))
    cue = agreement(dot, hit)
    if cue is None or cue == "On this path, ":
        return
    if cue == "On each pass, " and not any(
            x[1] == "Some" and loop_result(b, x) is not None for x in cases):
        return
    return hit


def for_operand(b, c, i, stage, n):
    # forwarded has already proved one Use assignment, an unnamed slot
    # with that sole definition and a sole read at this argument.
    read, store, arg = (b.events[x] for x in (i, stage, n))
    src, tmp = read["place"], store["place"]
    l, t = src["local"], tmp["local"]
    site = b.site(i)
    if (src["projection"] or tmp["projection"] or not noncopy(read) or not noncopy(arg)
            or c.block.get("lang") != "IntoIterator" or c.args != {1: n}
            or c.block["callee"] != "std::iter::IntoIterator::into_iter"
            or c.block["arguments"] != [site] or site != b.site(stage)
            or not b.v[l]["user"] or b.v[l]["copy_type"] or b.v[t]["copy_type"]
            or b.site(n) != c.site or c.site["lowering"] != ["Desugaring(ForLoop)"]
            or c.site["macros"] or site["macros"] or site["lowering"]
            or not resolved_use(b, l, site["span"], True)):
        return
    # The assignment may change rustc's region numbers but cannot
    # convert a different value or change the operand type at the call.
    if (tmp != arg["place"] or store["type"] != arg["type"]
            or not (read["repr"] == store["repr"] == arg["repr"])
            or not (b.v[l]["ty"] == b.v[t]["ty"] == erased(read["type"]) == erased(store["type"]))):
        return
    cycle = only(r for r in b.d.hir["cycle"] if r[4] == b.owner and r[:2] == tuple(c.site["callsite"]))
    a, z = site["span"]
    if not cycle or not cycle[0] < a < z < cycle[1]:
        return

    hits = []
    for dot, name in anchors(b, l):
        m = dot.m
        if (not on_site(b, i, m) or m.line != m.end or m.endpoints != (m.handle, None)
                or not m.binding or (m.binding.body, m.binding.local) != (b.body, l)
                or (a, z) not in b.d.tokens[m.handle] or access_name(b, i, m) != name):
            continue
        kind = "resource" if read["repr"]["glue"] else "value"
        mutable = mut_required(b, m, src)
        full = name + "’s " + kind + " has moved into the for loop."
        forms = ((full, " until you assign it a new value"),
                 (full, " until reassignment"),
                 (name + " moves into the for loop.", " until reassigned")) if mutable else ((full, ""),)
        short = " until reassigned" if mutable else ""
        for text, tail in forms:
            hit = on_path(b, i, dot, name, [quote(text), quote("You can’t use " + name + tail + ".")],
                          [quote(name + " moved into the for loop."), quote("Unusable" + short + ".")])
            if hit:
                hits.append(hit)
    hit = only(hits)
    if hit:
        # The source moves and the loop receives it. The text does
        # not mention storing it in an intermediate local.
        b.record([i, n], [hit], "named input moved into the for loop", via=[stage])
