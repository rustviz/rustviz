"""The return arrow names the reference, including its receipt by the caller.

Use the same instruction-level proof as the borrow reader. Only assign
credit to stores here. A reborrow of &mut *p names two distinct Ref
instructions, so require their exact consecutive slots and both loans.
"""
from rv3_borrows import erased, issued
from rv3_observe import only


def store(b, a, issue):
    e = b.events[issue]
    w = b.events[a]
    v = b.v[w["place"]["local"]]
    return (w["k"] == "Assignment" and issued(b, a) == issue and w["op"] == "Ref"
            and w["at"] == e["at"] and w["place"] == e["store"] and not w["place"]["projection"]
            and not w["fields"] and w["input"] is None and not w["constant"] and not w["aggregate"]
            and not v["user"] and not v["arg"] and w["auto_ref"] and not w["unsize_slice"] and w["successor"] is None
            and not w["repr"]["glue"] and v["ref"] and not v["needs_drop"] and not v["guard_ref"]
            and v["copy_type"] == v["immutable_ref"] == (e["kind"] == "Shared")
            and v["ty"] == erased(w["type"]) and not b.rows[a]["rule"] and not b.reasons[a])


def caller_stores(b):
    if not b.v[0]["ref"] or b.raw["kind"] != "Fn":
        return
    # The other reader is installed by the product. Older stand-alone
    # checkouts do not have this compiler and arrow proof.
    try:
        from rv3_link_o_caller import delivered, source, evidence
    except ModuleNotFoundError as error:
        if error.name != "rv3_link_o_caller":
            raise
        return
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or b.events[i]["store"]["local"]:
            continue
        put = delivered(b, i)
        if put is None or not store(b, put, i) or not (pair := source(b, i)):
            continue
        j, steps = pair
        if i == j:
            reason = "return slot receives the reference through a named binding"
        else:
            a = only(steps)
            if (a is None or not store(b, a, j) or only(b.defs[b.events[i]["place"]["local"]]) != a
                    or b.events[i]["place"] != dict(b.events[a]["place"], projection=["deref"])
                    or b.v[b.events[a]["place"]["local"]]["ty"] != b.v[0]["ty"]):
                continue
            reason = "two reference stores in the return reborrow"
        hit = only(evidence(b, i, j))
        if hit:
            b.record([*steps, put], [hit], reason, via=list(dict.fromkeys([j, i])))
