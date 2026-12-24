"""Determine the destination of a move or copy from the raw MIR alone.

Each use must actually be at the call or lead into an unnamed temporary.
Track that temporary to its single consuming operation. Validate both
the code written at the call and the function the compiler lowered it to.
"""

import re
from evidence import Body, has, name_id, prefix, simple
from operation_token import sign

title = "written call destination"


def consuming(b, at, value):
    seen = {at}
    while True:
        successors = b.after(at)
        if len(successors) != 1:
            return
        at = successors[0]
        if at in seen:
            return
        seen.add(at)
        uses = [
            e
            for e in b.by_point.get(at, ())
            if e.get("place")
            and (prefix(value, e["place"]) or prefix(e["place"], value))
            and e["k"]
            in (
                "Move",
                "Copy",
                "Assignment",
                "CallResult",
                "DropSite",
                "ScopeEnd",
                "Borrow",
                "Reservation",
            )
        ]
        if not uses:
            continue
        if len(uses) != 1:
            return
        e = uses[0]
        if e["place"] == value and e["k"] in ("Copy", "Move"):
            return e
        return


def deliver(b, first):
    route = []
    seen = set()
    event = first
    while event:
        at = tuple(event["at"])
        if at in seen or not b.active(at):
            return
        seen.add(at)
        route.append([at, event["place"], event["k"], event.get("ordinal")])
        if event["op"] == "Call":
            block = b.next_block[at[0]]
            if tuple(block["end"]) != at or event.get("ordinal") is None:
                return
            if not block.get("call_source"):
                return
            return block, route
        outputs = [
            e
            for e in b.by_point[at]
            if e["k"] == "Assignment" and e["op"] in ("Use", "Aggregate", "Cast")
        ]
        if len(outputs) != 1:
            return
        value = outputs[0]["place"]
        if value["projection"] or not value["local"] or b.variable(value)["user"]:
            return
        event = consuming(b, at, value)


def label(b, what, ep):
    place = what.get("place")
    if (
        not place
        or not b.variable(place)
        or not isinstance(ep, dict)
        or "Column" not in ep
    ):
        return
    text = ep["Column"]["label"]
    if has(ep, b.id, place) and text == what["text"]:
        return True
    # Walk the actual dereferences in the printed operand. A Box
    # transfers its contents. A reference names its pointee.
    base = dict(place, projection=[])
    if not has(ep, b.id, base):
        return
    ty = simple(b.variable(place)["ty"])
    for part in place["projection"]:
        if part == "deref":
            if ty.startswith("Box<") and ty.endswith(">"):
                ty = ty[4:-1]
                text = "the value inside " + text
            elif ty.startswith("&"):
                text = "what " + text + " points to"
                ty = re.sub(r"^&(?:mut )?", "", ty)
            else:
                return
        elif (
            isinstance(part, dict)
            and "index" in part
            and ty.startswith("[")
            and ty.endswith("]")
        ):
            ty = ty[1:-1].split(";")[0]
            text = "an element of " + text
        else:
            return
    return what["text"] == text


def passage(x):
    # The frozen translator wraps a possible claim. The disputed
    # field is the destination. No condition is decided by this test.
    if x.tag == "May" and len(x.value) == 1:
        tag, value = next(iter(x.value.items()))
        if tag in ("Moves", "CopiedTo"):
            return x.change(tag=tag, value=value)
    return x


def fields(x):
    x = passage(x)
    v = x.value
    if x.tag == "Moves" and "Into" in v["to"]:
        return "Move", v["what"], v["to"]["Into"]
    if x.tag == "CopiedTo" and v.get("into"):
        return "Copy", v["what"], v["to"]["text"]


def prove(x):
    if x.group == "destination of an operand":
        if x.why != "dest":
            return
    elif x.group == "passage endpoints":
        if x.why not in ("one end", "arrow") or not x.arrow():
            return
    else:
        return
    f = fields(x)
    if not f:
        return
    how, what, dest = f
    b = x.b
    if not label(b, what, x.start):
        return
    source = x.start["Column"]["label"]
    sides = x.mid.split("@L")[0]
    if x.arrow() or ":fn:" in x.mid:
        if x.end != {"Function": dest}:
            return
        tip = ">" + name_id(dest)
        if not sides.endswith(tip):
            return
        sides = sides[: -len(tip)]
    if re.sub(r"@b\d+_p\d+(?=\.|$)", "", sides) != name_id(source):
        return
    for event in b.matching(how, what["place"]):
        sent = deliver(b, event)
        if not sent:
            continue
        block, route = sent
        at = route[-1][0]
        spelling = sign(block, b.site(at), b.src)
        if not spelling or spelling != dest:
            continue
        lo, hi = b.span(event["at"])
        if not lo <= x.row <= hi:
            continue
        return dict(
            body=b.id,
            send=how,
            route=route,
            callee=block.get("callee"),
            written=dest,
            span=b.site(at)["callsite"],
            operand=[lo, hi],
        )


def plant(x, proof):
    original = x
    x = passage(x)
    for name, invalid in mutations(x, proof):
        if original.tag == "May":
            invalid = invalid.change(tag="May", value={x.tag: invalid.value})
        yield name, invalid


def mutations(x, proof):
    how, what, dest = fields(x)
    yield "wrong row", x.shift()
    p = what["place"]
    missing = dict(p, local=len(x.b.vars) + 1)
    yield "different operand", x.with_value(what=dict(what, place=missing))
    yield "different source name", x.with_value(what=dict(what, text="other operand"))
    target = "absent_operation"
    invalid = dict(x.value["to"])
    invalid["Into" if how == "Move" else "text"] = target
    y = x.with_value(to=invalid)
    if x.arrow() or ":fn:" in x.mid:
        yield "swapped endpoints", x.change(start=x.end, end=x.start)
        sides, rest = x.mid.split("@L", 1)
        y = y.change(
            end={"Function": target},
            mid=sides[: -(len(name_id(dest)))] + target + "@L" + rest,
        )
    yield "other call and matching ID", y
    # Remove only this kind of operand of the named variable. There
    # may be two copies in the same expression, as in n * n.
    b = x.b
    events = [e for e in b.events if e["k"] != how or e["place"] != p]
    missing = Body(dict(b.raw, events=events), b.src)
    missing.captures = b.captures
    yield "no corresponding compiler input", x.change(b=missing)
