"""A call can explicitly name both the address and its reborrow.

A receipt saying that a parameter receives a reborrow of &x accounts
for the creation of &x as well as its adjustment. Prove both Ref
instructions and the exact operand received by that parameter.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_contact import on_site
from rv3_inventory import region_points
from rv3_link_issuance import paired, reference, subject
from rv3_link_phases import input_call
from rv3_observe import only, quote
from rv3_results import parameter


def reaches_call(b, first, c):
    """Only one normal continuation through any later arguments."""
    k = b.events[first]["at"][0]
    seen = set()
    while k != c.block["end"][0]:
        block = b.blocks[k]
        if k in seen or not block["real"] or block["cleanup"] or block.get("invalid"):
            return False
        seen.add(k)
        after = only(dst for dst in block["targets"] if not b.blocks[dst[0]]["cleanup"])
        if not after or after[1] != 0:
            return False
        k = after[0]
    return True


def address_chain(b, i, *, method=False):
    e = b.events[i]
    p = e["place"]
    if (e["kind"] != "Shared" or e["loan"] is None or not b.root(p["local"])
            or p["projection"] or b.site(i)["macros"]):
        return
    a = reference(b, i)
    if a is None:
        return
    j = sole(b, a, {"Borrow"})
    if j is None:
        return
    child = b.events[j]
    if (child["kind"] != "Shared" or child["place"] != dict(e["store"], projection=["deref"])
            or child["loan"] is not None or child["region"] == e["region"]
            or b.site(i)["span"] != b.site(j)["span"] or b.site(j)["macros"]):
        return
    stage = reference(b, j)
    if (stage is None or not b.events[stage]["auto_ref"]
            or b.v[e["store"]["local"]]["ty"] != b.v[child["store"]["local"]]["ty"]):
        return
    n = sole(b, stage, {"Move"})
    if n is None or not b.events[n]["move_out"] or not b.events[n]["copy_type"]:
        return
    c = input_call(b, stage, n)
    if (not c or c.written[-1] != ("method" if method else "call")
            or bool(c.block.get("method")) != method or not reaches_call(b, i, c)
            or tuple(c.block["end"]) not in region_points(b.raw["inferred"][str(child["region"])])):
        return
    span = tuple(b.site(i)["span"])
    if not only(r for r in b.d.hir["address"] if r[4] == b.owner and r[:2] == span):
        return
    x, y = span
    use = only(r for r in b.d.hir["use"] if r[4] == b.owner and x < r[0] < r[1] <= y)
    if (not use or use[1] != y or b.d.source[x:use[0]].strip() != b"&"
            or not c.written[0] < x < y < c.written[1]):
        return
    return c, b.events[n]["ordinal"], (i, a, j, stage, n)


def formal(b, c, slot):
    label = parameter(c, slot)
    target = only(raw for raw in b.d.bodies.values() if raw["name"] == c.block["callee"])
    if not target or not label:
        return
    arg = target["vars"][slot]
    if (not arg["ref"] or not arg["immutable_ref"] or not arg["copy_type"]
            or arg["ty"] != b.v[b.events[c.args[slot]]["place"]["local"]]["ty"]):
        return
    if only(k for k in range(1, len(c.block["arguments"]) + 1)
            if parameter(c, k) == label) == slot:
        return label


def address_inputs(b):
    by_call = defaultdict(dict)
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"]:
            continue
        chain = address_chain(b, i)
        if chain:
            c, slot, steps = chain
            by_call[c.result][slot] = (c, steps)
    for slots in by_call.values():
        for slot, (c, steps) in slots.items():
            i = steps[0]
            if b.reasons[i]:
                continue
            # Two operands of one call may borrow the same local. Use
            # the actual named / numbered slots to tell them apart.
            others = {path[0] for pos, (_, path) in slots.items() if pos != slot}
            param = formal(b, c, slot)
            for t in b.participants[b.events[i]["place"]["local"]]:
                m = t.m
                if not on_site(b, steps[-1], m):
                    continue
                actor = subject(b, i, m, roles=("call", "dot"))
                if not actor:
                    continue
                label = "&" + actor
                for name in c.names():
                    terms = [("[Aa]" + quote(f"rgument {slot} of {name}"), f"argument {slot} of {name}")]
                    if param:
                        terms.append((quote(f"{param} in {name}"), f"{param} in {name}"))
                    for long, short in terms:
                        hit = paired(b, i, t,
                                     long + quote(f" receives an immutable reborrow of {label}."),
                                     "[Ii]" + quote(f"mmutable reborrow of {label} for {short}."),
                                     distinguished=others)
                        if hit:
                            b.record(steps, [hit], "explicit address reborrowed for call input " + str(slot),
                                     via=[c.result])
                            break
                    if b.reasons[i]:
                        break
                if b.reasons[i]:
                    break
