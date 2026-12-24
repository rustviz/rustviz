"""Adjudicate a call across lines or a closure across MIR bodies.

A use inserted after the header of a multi-line call is still inside the
arguments. A use after a closure expression refers to the enclosing scope.
In each case identify the actual compiler point of the assertion.
"""

from evidence import Body, simple, has, raw_id, prefix
from temporary import called
import copy, re

title = "calls and closures"
result_place = dict(local=0, projection=[])


def names(b, what):
    p = what.get("place")
    if not p or not b.variable(p):
        return False
    label = what.get("var", what["text"])
    return any(
        n["name"] == label
        and (
            p == n["place"]
            and what["text"] == label
            or p["projection"]
            and prefix(n["place"], p)
            and label in what["text"]
        )
        for n in b.variable(p).get("names", [])
    )


def noun(ty, generic=False):
    ty = simple(ty)
    if ty.startswith("&mut "):
        return "mutable reference"
    if ty.startswith("&"):
        return "immutable reference"
    if generic and re.fullmatch("[A-Z]([0-9]+)?", ty):
        return "value"
    return ty.split("<", 1)[0]


def captured(x):
    b = x.b
    if b.raw["kind"] != "Closure":
        return
    n = x.value["what"]
    p = n.get("place")
    if not p or not has(x.start, b.id, p) or not names(b, n):
        return
    if p["local"] != 1 or not b.vars[1]["arg"]:
        return
    ds = b.vars[1].get("names", [])
    if not any(d["name"] == n["text"] and d["place"] == p for d in ds):
        return
    field = (
        p["projection"][1:]
        if b.vars[1]["ref"] and p["projection"][:1] == ["deref"]
        else p["projection"]
    )
    if not field or not isinstance(field[0], dict) or "field" not in field[0]:
        return
    if x.tag == "Reads":
        if x.value["discriminant"]:
            return
        for e in b.matching("Copy", p):
            if b.line(e["at"]) == x.row and e["op"] in ("Operator", "Use", "Cast"):
                return dict(action="read in closure", body=b.id, at=e["at"], field=p, op=e["op"])
        return
    if b.raw["source"]["line"] != x.row or len(field) != 1:
        return
    if not b.matching("Parameter", dict(local=1, projection=[])):
        return
    for outer, init in b.captures:
        for e in outer.by_point[tuple(init["at"])]:
            if e["k"] not in ("Copy", "Move") or e.get("ordinal") != field[0]["field"]:
                continue
            src = outer.variable(e["place"])
            ty = noun(e["type"], src.get("has_param", False))
            if x.value["noun"] != ty or x.value["owns"] != e["repr"]["glue"]:
                continue
            return dict(
                action="entry",
                body=b.id,
                field=p,
                outer=outer.id,
                at=init["at"],
                source=e["place"],
                type=e["type"],
                glue=e["repr"]["glue"],
            )


def returned_closure(x):
    if x.end != "Caller" or not isinstance(x.start, dict) or "Column" not in x.start:
        return
    what = x.value["what"]
    p = what.get("place")
    b = x.b
    if not p or not names(b, what) or not has(x.start, b.id, p):
        return
    if x.tag == "Moves":
        if x.value["to"] != {"Into": "the closure"}:
            return
        method = "Move"
    elif x.tag == "CopiedTo":
        if not x.value.get("into") or x.value.get("to") != {"text": "the closure"}:
            return
        method = "Copy"
    left, sep, right = x.mid.partition(">caller@L")
    if (
        not sep
        or raw_id(left) != what["text"].replace(" ", "_")
        or not x.mid.endswith(":arrow:" + method.lower())
    ):
        return
    for e in b.matching(method, p):
        if e.get("op") != "Aggregate" or b.line(e["at"]) != x.row:
            continue
        for init in b.by_point[tuple(e["at"])]:
            if (
                init["k"] == "Assignment"
                and init["place"] == result_place
                and (init.get("aggregate") or {}).get("kind") == "closure"
            ):
                return dict(
                    action="return closure",
                    body=b.id,
                    at=e["at"],
                    index=e["ordinal"],
                    method=method,
                    owner=init["aggregate"]["owner"],
                    source=p,
                )


def through_argument(b, borrow, call):
    """Find a single-use chain from the borrow to a consumed argument.

    The outer call can be behind another call, a reborrow, an unsizing
    coercion or the construction of a closure argument.
    """
    at = tuple(borrow["at"])
    p = borrow["store"]
    chain = []
    seen = {at}
    while True:
        nxt = b.after(at)
        if len(nxt) != 1 or nxt[0] in seen:
            return
        at = nxt[0]
        seen.add(at)
        here = b.by_point[at]
        uses = [
            e
            for e in here
            if e.get("place", {}).get("local") == p["local"]
            and e["k"]
            in (
                "Move",
                "Copy",
                "Borrow",
                "Reservation",
                "Assignment",
                "CallResult",
                "DropSite",
                "ScopeEnd",
            )
        ]
        if not uses:
            continue
        if len(uses) != 1:
            return
        u = uses[0]
        k = u["k"]
        chain.append([at, p, k])
        if k in ("Borrow", "Reservation") and u["place"]["projection"] == p["projection"] + [
            "deref"
        ]:
            p = u["store"]
        elif k in ("Move", "Copy") and u["place"] == p:
            if u["op"] == "Call":
                if list(at) == call["at"] and u["ordinal"] > 0:
                    return chain
                return
            candidates = [
                e
                for e in here
                if e["k"] == "Assignment"
                and (e["op"] in ("Use", "Aggregate") or e.get("unsize_ref"))
            ]
            if len(candidates) != 1:
                return
            p = candidates[0]["place"]
        else:
            return
        if p["projection"] or not p["local"] or b.variable(p)["user"]:
            return


def parent_of(b, borrow):
    if borrow.get("loan") is not None:
        return next(
            (
                a
                for a in b.raw["loans"]
                if a["at"] == borrow["at"]
                and a["place"] == borrow["place"]
                and a["store"] == borrow["store"]
                and a["kind"] == borrow["kind"]
            ),
            None,
        )
    # A shared reborrow through a shared reference may have no separate
    # BorrowIndex. Require a unique reaching reference with a real loan.
    p = borrow["place"]
    if p["projection"] != ["deref"] or borrow["kind"] != "Shared":
        return
    ref = dict(p, projection=[])
    v = b.variable(ref)
    if not v["immutable_ref"] or v["arg"]:
        return
    writes = b.matching("Assignment", ref) + b.matching("CallResult", ref)
    if len(writes) != 1:
        return
    return next(
        (
            a
            for a in b.raw["loans"]
            if a["store"] == ref and writes[0]["at"] == a["at"] and a["kind"] == "Shared"
        ),
        None,
    )


def argument(x):
    v = x.value
    b = x.b
    if v.get("then") != "OnlyHere" or not isinstance(v["by"], dict):
        return
    callee = v["by"].get("Call")
    p = v["what"].get("place")
    if not p or not callee or not names(b, v["what"]):
        return
    if not (has(x.start, b.id, p) or has(x.start, b.id, dict(p, projection=[]))):
        return
    for borrow in b.matching("Borrow", p) + b.matching("Reservation", p):
        if b.line(borrow["at"]) != x.row:
            continue
        if borrow["kind"] != "Shared" and not borrow["kind"].startswith("Mut"):
            continue
        mode = "Shared" if borrow["kind"] == "Shared" else "Mutable"
        if mode != v["how"] or bool(v.get("reborrow")) != ("deref" in p["projection"]):
            continue
        loan = parent_of(b, borrow)
        if not loan:
            continue
        for e in b.matching("LoanEnd", loan["place"]):
            if e["loan"] != loan["loan"] or e.get("imaginary") or not b.active(e["successor"]):
                continue
            at = tuple(e["at"])
            lo, hi = b.span(at)
            if hi == lo or not lo <= x.row <= hi:
                continue
            for call in b.by_point[at]:
                if (
                    call["k"] != "CallResult"
                    or not call["successor"]
                    or call["successor"] != e["successor"]
                ):
                    continue
                if not called(b, at, callee, call["callee"]):
                    continue
                chain = through_argument(b, borrow, call)
                if not chain:
                    continue
                return dict(
                    action="until return",
                    body=b.id,
                    borrow=borrow["at"],
                    chain=chain,
                    callee=call["callee"],
                    loan=loan["loan"],
                    edge=[e["at"], e["successor"]],
                    span=[lo, hi],
                )


def produced(x):
    b = x.b
    v = x.value
    n = v["what"]
    p = n.get("place")
    if not p or not names(b, n) or not has(x.end, b.id, p) or not x.ids(function=True):
        return
    label = x.start.get("Function")
    if not label:
        return
    for call in b.events:
        if call["k"] != "CallResult" or not call["successor"] or not b.active(call["at"]):
            continue
        if b.line(call["at"]) != x.row or not called(b, call["at"], label, call["callee"]):
            continue
        if noun(call["type"]) != v["noun"]:
            continue
        # A block on the right of an assignment can evaluate the result
        # on a different row from the left side rustc assigns into.
        at = tuple(call["at"])
        dest = call["place"]
        if not dest["local"] or dest["projection"] or b.variable(dest)["user"]:
            continue
        visited = {at}
        while True:
            following = b.after(at)
            if len(following) != 1 or following[0] in visited:
                break
            at = following[0]
            visited.add(at)
            here = b.by_point[at]
            uses = [
                a
                for a in here
                if a.get("place", {}).get("local") == dest["local"]
                and a["k"]
                in (
                    "Move",
                    "Copy",
                    "Assignment",
                    "CallResult",
                    "Borrow",
                    "Reservation",
                    "ScopeEnd",
                    "DropSite",
                )
            ]
            if not uses:
                continue
            if len(uses) != 1 or uses[0]["place"] != dest or uses[0]["k"] not in ("Move", "Copy"):
                break
            if b.line(at) == x.row:
                break
            if any(
                a["k"] == "Assignment"
                and a["op"] == "Use"
                and a["place"] == p
                and noun(a["type"]) == v["noun"]
                for a in here
            ):
                return dict(
                    action="result",
                    body=b.id,
                    call=call["at"],
                    callee=call["callee"],
                    via=dest,
                    store=at,
                    target=p,
                )
            break


def prove(x):
    if (
        x.tag == "Holds"
        and x.group == "state when a parameter arrives"
        and x.why in ("state", "paths", "type")
    ):
        return captured(x)
    if x.tag == "Reads" and x.why == "act":
        return captured(x)
    if x.tag in ("Moves", "CopiedTo") and x.kind == "arrow" and x.why in ("arrow", "one end"):
        return returned_closure(x)
    if x.tag == "BorrowMade" and x.why == "stretch":
        return argument(x)
    if x.tag == "GetsNew" and x.why == "act":
        return produced(x)


def plant(x, proof):
    yield "wrong row", x.shift()
    yield "different binding", x.with_value(what=dict(x.value["what"], place=result_place))
    yield "different name", x.with_value(
        what=dict(x.value["what"], text="a name nobody wrote", var="missing")
    )
    if x.tag == "Holds":
        yield "wrong ownership", x.with_value(owns=not x.value["owns"])
        other = copy.copy(x.b)
        other.captures = []
        yield "missing capture initializer", x.change(b=other)
    if x.tag in ("Holds", "GetsNew"):
        yield "different type", x.with_value(noun="absent type")
    if x.tag == "Reads":
        yield "wrong operation", x.with_value(discriminant=True)
    if x.tag in ("Moves", "CopiedTo", "GetsNew"):
        yield "reverse arrow", x.change(start=x.end, end=x.start)
        yield "wrong endpoint", x.change(
            mid=(
                x.mid.replace(">caller@", ">another@")
                if x.end == "Caller"
                else "wrong>" + x.mid.partition(">")[2]
            )
        )
    if x.tag == "BorrowMade":
        yield "different call", x.with_value(by={"Call": "not_the_callee"})
        yield "wrong mode", x.with_value(
            how="Shared" if x.value["how"] == "Mutable" else "Mutable"
        )
        yield "different duration", x.with_value(then="GoesOn")
        b = x.b
        raw = dict(
            b.raw,
            events=[e for e in b.events if e["k"] != "LoanEnd" or not b.active(e["successor"])],
        )
        yield "only cleanup ends", x.change(b=Body(raw, b.src))
