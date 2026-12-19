"""Check a nested result against its input on the same pointer target.

Rebuild the two calls from normal MIR edges and HIR spans. Compare
actual sentence positions in both styles. No proof IDs, tooltip rules or
producer ordering are read. This screen does not give coverage credit.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import check_path, on_site
from rv3_inventory import region_points
from rv3_link_address import address_chain, address_inputs, formal as address_formal
from rv3_link_guards import guard_views, origin
from rv3_link_issuance import paired, reference, subject, unique_path
from rv3_link_phases import input_call
from rv3_observe import Body, only, pointer_targets, quote
from rv3_results import parameter


def candidate(words):
    return any("reborrow" in s.lower() and ("result" in s or "slice from" in s) for s in words)


def consumer(b, inner):
    """A single normal result used directly or adjusted for an argument."""
    i = inner.result
    e = b.events[i]
    if (not inner.written or b.blocks[e["at"][0]]["cleanup"]
            or e["successor"][1] != 0 or not b.blocks[e["successor"][0]]["real"]):
        return
    k = sole(b, i, {"Borrow", "Move"})
    if k is None:
        return
    source = b.events[k]
    stage = i
    if source["k"] == "Borrow":
        if (source["kind"] != "Shared" or source["place"] != dict(e["place"], projection=["deref"])
                or source["at"] != e["successor"]):
            return
        stage = reference(b, k)
        if stage is None:
            return
        k = sole(b, stage, {"Move"})
        if k is None:
            return
    moved = b.events[k]
    if moved["at"][0] != e["successor"][0] or not moved["move_out"]:
        return
    outer = input_call(b, stage, k)
    if not outer:
        return
    if stage != i and tuple(moved["at"]) not in region_points(b.raw["inferred"][str(source["region"])]):
        return
    return outer, moved["ordinal"], stage != i


def distinct(t, hit):
    if not hit:
        return False
    for seq, (start, width) in zip(t.words, hit[1:], strict=True):
        if width != 1 or seq.count(seq[start]) != 1:
            return False
    return True


def addresses(b):
    """An explicit address and its call adjustment both feed this formal."""
    address_inputs(b)
    for i in b.kind["Borrow"]:
        key = only(b.reasons[i])
        if key is None:
            continue
        chain = address_chain(b, i)
        if not chain:
            continue
        inner, _, steps = chain
        indices, cites, _ = b.conclusions[key]
        if tuple(indices) != steps or len(cites) != 1:
            continue
        incoming = cites[0]
        t = b.by_target[incoming[0]]
        if t.m.role not in ("dot", "call") or not distinct(t, incoming):
            continue
        relation = consumer(b, inner)
        if not relation:
            continue
        outer, pos, adjusted = relation
        slot = outer.argument(pos - 1)
        if not slot or slot[:5] != inner.written[:5] or outer.written[-1] != "call":
            continue
        formal = parameter(outer, pos)
        if not formal:
            continue
        callee = only(inner.names())
        fn = only(outer.names())
        if not callee or not fn:
            continue
        dest = formal + " in " + fn
        if adjusted:
            full = quote(dest + " receives an immutable reborrow of " + callee + "’s result.")
            short = "[Ii]" + quote("mmutable reborrow of " + callee + "’s result for " + dest + ".")
        else:
            full = "[Tt]" + quote("he result of " + callee + " goes to " + dest + ".")
            short = quote(callee + "’s result goes to " + dest + ".")
        sent = paired(b, inner.result, t, full, short)
        if distinct(t, sent):
            yield i, inner, outer, t, incoming, sent

        # A condition on the first input can qualify the entire
        # three-sentence sequence on one mark. Only extend it across
        # the other actual formal of the very same two-input call.
        # Verify the heading again for all three statements. No new
        # event receipt is recorded even when the group checks out.
        if inner.args.keys() != {1, 2} or inner.args[1] != steps[-1]:
            continue
        if not all(span == [0, 1] for span in incoming[1:]):
            continue
        prefix = t.words[0][0][0]
        if (not prefix or t.words[1][0][0] != prefix
                or any(len(seq) < 3 or seq[1][0] or seq[2][0] for seq in t.words)):
            continue
        p = b.events[i]["place"]
        second = only(n for n in b.kind["Borrow"]
                      if n != i and b.events[n]["place"] == p
                      and b.events[n]["at"][0] == inner.block["end"][0]
                      and b.events[i]["at"][0] == inner.block["end"][0]
                      and b.events[i]["at"][1] < b.events[n]["at"][1] < inner.block["end"][1]
                      and not b.rows[n]["rule"])
        if second is None or b.reasons[second]:
            continue
        chain = address_chain(b, second)
        if (not chain or chain[0].result != inner.result or chain[1] != 2
                or chain[2][-1] != inner.args[2] or not on_site(b, chain[2][-1], t.m)):
            continue
        what = subject(b, second, t.m, roles=("dot", "call"))
        label = address_formal(b, inner, 2)
        if (not what or not label or not unique_path(b, second, t.m, prefix, distinguished={i})
                or not check_path(b, inner.result, t.m, prefix)
                or not check_path(b, outer.result, t.m, prefix)):
            continue
        param = label + " in " + callee
        later = t.match(quote(param + " receives an immutable reborrow of &" + what + "."),
                        quote("Immutable reborrow of &" + what + " for " + param + "."))
        whole = t.match(full, short)
        if (distinct(t, later) and distinct(t, whole)
                and all(sorted([a, z]) == [[1, 1], [2, 1]]
                        for a, z in zip(later[1:], whole[1:], strict=True))):
            yield second, inner, outer, t, later, whole


def guards(b):
    """A shared guard slot supplies String::deref and then a str method."""
    guard_views(b)
    for view in b.kind["GuardView"]:
        source = origin(b, view)
        key = only(b.reasons[view])
        if not source or key is None:
            continue
        guard, assignment, *_ = source
        initial = b.events[guard]
        if not b.root(initial["place"]["local"]) or initial["place"]["projection"]:
            continue
        slot = initial["store"]
        i = only(j for j in b.kind["Borrow"]
                 if b.events[j]["place"] == dict(slot, projection=["deref", "deref"])
                 and b.reaches(assignment, j))
        if i is None or b.events[i]["kind"] != "Shared":
            continue
        stage = reference(b, i)
        if stage is None:
            continue
        move = sole(b, stage, {"Move"})
        inner = call(b, move) if move is not None else None
        if (not inner or inner.block["callee"] != "std::ops::Deref::deref" or inner.args != {1: move}
                or b.definition(move) != stage or b.v[initial["place"]["local"]]["ty"] != "&std::string::String"
                or b.v[b.events[inner.result]["place"]["local"]]["ty"] != "&str"):
            continue
        relation = consumer(b, inner)
        if not relation:
            continue
        outer, pos, adjusted = relation
        if (not adjusted or pos != 1 or outer.written != inner.written or outer.written[-1] != "method"
                or not outer.argument(0) or outer.argument(0)[:2] != tuple(b.site(i)["span"])):
            continue
        target = b.conclusions[key][1][0][0]
        t = b.by_target[target]
        binding = t.m.binding
        if (not binding or (binding.body, binding.local) != (b.body, initial["place"]["local"])
                or t.m.role != "dot" or t.m.line != outer.written[8]):
            continue
        arg = outer.argument(0)
        use = only(u for u in b.d.hir["use"] if u[:5] == arg[:5])
        if not use or use[5:7] != (binding.start, binding.stop):
            continue
        fn, name = outer.function, binding.name
        incoming = paired(b, i, t, quote(fn + " borrows *" + name + " immutably."),
                          "[Ii]" + quote("mmutable borrow of *" + name + " for " + fn + "."))
        sent = paired(b, inner.result, t, quote(fn + " reborrows the slice from " + name + " immutably."),
                      "[Ii]" + quote("mmutable reborrow of the slice from " + name + " for " + fn + "."))
        if distinct(t, incoming) and distinct(t, sent):
            yield i, inner, outer, t, incoming, sent


def inspect(d):
    if not any(candidate(m.words) for m in d.marks if m.hit and m.role in ("call", "dot")):
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d, raw, targets)
        for route in (addresses, guards):
            for i, inner, outer, t, incoming, sent in route(b):
                for s in (0, 1):
                    a, n = incoming[s+1]
                    z, _ = sent[s+1]
                    if a + n <= z:
                        d.stats["input before result"] += 1
                    else:
                        d.flag(t.m, "result before input", [
                            b.body, i, b.events[i]["at"], inner.result, inner.block["end"],
                            outer.result, outer.block["end"], incoming, sent], s)
