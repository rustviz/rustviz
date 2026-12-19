"""An explicit inner borrow starts by storing a temporary reference.

Check the outer construction, its corresponding environment projection
and the precise inner address or callable. Credit only the private Ref
destination of that instruction, never a use of the reference.
"""
from rv3_link_captured import environment
from rv3_observe import only


def address(b, f, i, reader):
    q = b.events[i]
    site = reader.field_use(b, f, i)
    if (not site or q["kind"] not in ("Shared", "Mut { kind: Default }")
            or (a := reader.stage(b, i, f)) is None or b.rows[a]["rule"] or b.reasons[a]):
        return
    shared = q["kind"] == "Shared"
    # stage() also accepts the return place for one direct borrow.
    # A return needs more than a start cue. Accept only scratch storage.
    if not b.scratch(q["store"]["local"]) or b.site(a) != b.site(i):
        return
    use, callable_value = site
    via = [i]
    if callable_value:
        proof = reader.invoke(b, i, a)
        if not proof:
            return
        via.extend(proof[1])
    elif b.source(i) != ("&" if shared else "&mut ") + f.binding.name:
        return
    kind = "immutable" if shared else "mutable"
    start = only(reader.starts(b, i, f, use, kind))
    if start:
        return a, start[2], via


def capture_stores(b):
    if b.raw["kind"] != "Closure":
        return
    # The integrated product supplies the independent capture reader.
    try:
        import rv3_link_o_captureloans as reader
    except ModuleNotFoundError as error:
        if error.name != "rv3_link_o_captureloans":
            raise
        return
    fields = list(environment(b))
    for i in b.kind["Borrow"]:
        if b.events[i]["place"]["local"] != 1 or b.rows[i]["rule"]:
            continue
        f = only(f for f in fields if f.place == b.events[i]["place"])
        if f and (r := address(b, f, i, reader)):
            a, hit, via = r
            b.record([a], [hit], "reference store at an inner capture borrow",
                     capture=f.binding, via=via)
