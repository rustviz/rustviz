"""Prove a named temporary destination by a real store and actual drop.

Do not assume the last user of the value is its only possible destination.
An early return in another argument can drop the first argument. Match the
compiler operand, follow direct stores, and require real destructor code for
the recipient. Nothing here uses the page's lifetime or operand analysis.
"""

from evidence import simple, has, prefix, variant
import copy, re

title = "temporary with a real drop"


def dropping(b, p):
    v = b.variable(p)
    if (
        not v
        or not p["local"]
        or p["projection"]
        or not v["needs_drop"]
        or v["arg"]
        or v["user"]
        or v["static"]
    ):
        return

    def part(q):
        return q and prefix(p, q) and "deref" not in q["projection"]

    # The drop either consumes the root or one of its owned components.
    # Do not credit cleanup-only blocks or a drop of a pointee.
    return sorted(
        {x["runtime"][0] for x in b.raw["runtime"] if not x["cleanup"] and part(x.get("place"))}
        | {
            x["bb"]
            for x in b.raw["runtime_graph"]
            if not x["cleanup"] and x.get("box") and part(x["box"].get("place"))
        }
    )


def named(b, n):
    if not isinstance(n, dict):
        return
    p = n.get("place")
    if not p:
        return
    blocks = dropping(b, p)
    if not blocks:
        return
    ty = b.variable(p)["ty"]
    if n["text"] not in {"the temporary " + ty, "the temporary " + simple(ty)}:
        return
    return blocks


def reaches(b, read, goal):
    """Follow an operand over assignments to direct unnamed storage.
    Require one occurrence, a definite successor and no intervening uses.
    Stop at a control choice, an overwrite, a borrow or a computed value.
    """
    chain = []
    place = read["place"]
    at = tuple(read["at"])
    seen = set()
    while at not in seen:
        seen.add(at)
        here = b.by_point[at]
        stores = [e for e in here if e["k"] == "Assignment"]
        if len(stores) != 1:
            return
        op = stores[0]
        if op["op"] not in ("Use", "Aggregate"):
            return
        out = op["place"]
        chain.append([at, read["k"], read.get("ordinal"), place, out])
        if out == goal:
            return chain
        v = b.variable(out)
        if (
            not v
            or v["user"]
            or v["arg"]
            or not out["local"]
            or out["projection"]
            or op["op"] != "Use"
            or v.get("static")
            or dropping(b, out)
        ):
            return
        place = out
        while True:
            after = b.after(at)
            if len(after) != 1 or after[0] in seen:
                return
            at = after[0]
            uses = [
                e
                for e in b.by_point.get(at, ())
                if e.get("place", {}).get("local") == out["local"]
                and e["k"]
                in ("Move", "Copy", "Assignment", "CallResult", "Borrow", "ScopeEnd", "DropSite")
            ]
            if uses:
                if (
                    len(uses) != 1
                    or uses[0]["place"] != out
                    or uses[0]["k"] not in ("Move", "Copy")
                ):
                    return
                read = uses[0]
                break
            seen.add(at)


def transfer(x, n, what, method):
    b = x.b
    if not n or not what:
        return
    blocks = named(b, n)
    if not blocks:
        return
    a = what.get("place")
    target = n["place"]
    if not a or a == target or not b.variable(a):
        return
    var = b.variable(a)
    debug = var.get("names", [])
    if not debug or not any(what.get("var", what["text"]) == d["name"] for d in debug):
        return
    if not a["projection"] and not any(what["text"] == d["name"] for d in debug):
        return
    if not has(x.start, b.id, a):
        return
    if x.arrow() and (not x.ids() or not has(x.end, b.id, target)):
        return
    for e in b.matching(method, a):
        if b.line(e["at"]) != x.row:
            continue
        trail = reaches(b, e, target)
        if trail:
            return dict(action=method, body=b.id, route=trail, drop=blocks, recipient=target)


def called(b, at, label, actual):
    if not actual or not label:
        return False
    if label == actual or label == actual.split("::")[-1]:
        return True
    code = b.code(at)
    if label.endswith("!"):
        return label in code and any(label.rstrip("!") in str(h) for h in b.site(at)["macros"])
    return label.split("::")[-1] == actual.split("::")[-1] and label in code


def result(x):
    b = x.b
    n = x.value["what"]
    blocks = named(b, n)
    if not blocks or not x.ids() or not has(x.end, b.id, n["place"]):
        return
    if not isinstance(x.start, dict):
        return
    called_as = x.start.get("Function")
    for e in b.matching("CallResult", n["place"]):
        at = e["at"]
        if not e["successor"] or b.line(at) != x.row or not called(b, at, called_as, e["callee"]):
            continue
        ty = simple(e["type"])
        if x.value["noun"] != ty:
            continue
        return dict(
            action="result",
            body=b.id,
            call=at,
            callee=e["callee"],
            recipient=n["place"],
            drop=blocks,
        )


def returned(x):
    b = x.b
    if not x.ids() or len(x.value["of"]) != 1:
        return
    n = x.value["of"][0]
    blocks = named(b, n)
    if not blocks or not has(x.end, b.id, n["place"]):
        return
    last = x.value.get("last")
    if not last or not last.get("place") or not has(x.start, b.id, last["place"]):
        return
    for loan in b.raw["loans"]:
        if loan["place"] != n["place"] or loan["store"] != last["place"]:
            continue
        kind = loan["kind"]
        if kind != "Shared" and not kind.startswith("Mut"):
            continue
        if x.value["how"] != ("Shared" if kind == "Shared" else "Mutable"):
            continue
        # The rendered return arrow has the borrower and its lender.
        # The source row of a direct, non-cleanup end must agree too.
        for e in b.matching("LoanEnd", loan["place"]):
            if (
                e.get("loan") != loan["loan"]
                or e.get("imaginary")
                or not b.active(e["successor"])
            ):
                continue
            if b.line(e["at"]) != x.row:
                continue
            return dict(
                action="return", body=b.id, loan=loan, edge=[e["at"], e["successor"]], drop=blocks
            )


def prove(x):
    if x.kind == "arrow" and x.why in ("one end", "arrow"):
        if x.tag == "GetsNew":
            return result(x)
        if x.tag == "BorrowEnds":
            return returned(x)
    elif x.why != "dest" or x.form != "moves":
        return
    if x.tag == "Moves" and isinstance(x.value.get("to"), dict):
        return transfer(x, x.value["to"].get("Place"), x.value["what"], "Move")
    if x.tag == "CopiedTo":
        return transfer(x, x.value["to"], x.value["what"], "Copy")


def plant(x, proof):
    v = copy.deepcopy(x.value)
    what = {"text": "the temporary u32", "place": {"local": 0, "projection": []}}
    if x.tag == "BorrowEnds":
        a = v["of"][0]
    elif x.tag == "GetsNew":
        a = v["what"]
    elif x.tag == "Moves":
        a = v["to"]["Place"]
    else:
        a = v["to"]
    b = x.b
    undisposed = copy.copy(b)
    undisposed.raw = dict(b.raw, runtime=[], runtime_graph=[])
    yield "no drop in runtime MIR", x.change(b=undisposed)
    p = a["place"]
    for i, d in enumerate(b.vars):
        q = dict(local=i, projection=[])
        if i == p["local"] or d["ty"] != b.variable(p)["ty"] or not dropping(b, q):
            continue
        # A different, existing owner of this very type. Preserve the label.
        # A diagram alone cannot establish which storage rustc wrote.
        a["place"] = q
        yield "other temporary of the same type", x.change(value=copy.deepcopy(v))
        a["place"] = p
        break
    a["text"] = "the temporary __NotTheType"
    yield "wrong type", x.change(value=copy.deepcopy(v))
    a.clear()
    a.update(what)
    yield "replace by return place", x.change(value=v)
    yield "wrong line", x.shift()
    if x.arrow():
        yield "reversed arrow", x.change(start=x.end, end=x.start)
        yield "different source on arrow", x.change(mid="wrong_source>" + x.mid.split(">", 1)[-1])
    if x.tag == "GetsNew":
        yield "false result noun", x.with_value(noun="a different type")
    if x.tag in ("Moves", "CopiedTo"):
        yield "wrong operand", x.with_value(what=what)
    if x.tag == "BorrowEnds":
        yield "reverse mode", x.with_value(
            how="Shared" if x.value["how"] == "Mutable" else "Mutable"
        )
