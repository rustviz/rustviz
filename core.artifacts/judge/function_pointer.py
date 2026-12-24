"""Recognize the outer type, preserving rustc's higher-ranked binders.

This proof is for a type objection only. An accepted function pointer
cannot by itself justify the state of a line or the result of a call.
"""

import copy, re
from evidence import has
from calls import names

title = "function pointer"
signature = re.compile(
    r"""^
    (?:for<\s*(?:'[a-zA-Z_]\w*(?:\s*,\s*'[a-zA-Z_]\w*)*)?\s*>\s+)?
    (?:unsafe\s+)?
    (?:extern\s+"[^"]+"\s+)?
    fn\( """,
    re.X,
)


def is_pointer(ty):
    # A function *item* also displays a signature, followed by {path}.
    return signature.match(ty) and not ty.endswith("}")


def prove(x):
    if x.why != "type" or x.tag not in ("Passed", "GetsNew", "Holds"):
        return
    if x.value.get("noun") != "function pointer":
        return
    b = x.b
    passed = x.tag == "Passed"
    what = x.value["to" if passed else "what"]
    p = what.get("place")
    if not p or p["projection"] or not names(b, what):
        return
    if not has(x.end if passed and x.arrow() else x.start, b.id, p):
        return
    v = b.variable(p)
    if (
        not v["copy_type"]
        or v["ref"]
        or v["needs_drop"]
        or not is_pointer(v["ty"])
        or v["source"]["line"] > x.row
    ):
        return
    if passed:
        if (
            not v["arg"]
            or x.value["moves"]
            or x.value["caller"] != "OfFunction"
            or x.arrow()
            and x.start != "Caller"
            or not b.matching("Parameter", p)
        ):
            return
    elif x.tag == "Holds":
        if x.value["owns"]:
            return
    else:
        if not any(
            b.line(a["at"]) == x.row and a["type"] == v["ty"]
            for a in b.matching("Assignment", p) + b.matching("CallResult", p)
        ):
            return
    return dict(body=b.id, place=p, ty=v["ty"], action=x.tag)


def plant(x, proof):
    yield "wrong row", x.shift()
    yield "reference claimed", x.with_value(noun="immutable reference")
    yield "raw pointer claimed", x.with_value(noun="raw pointer")
    field = "to" if x.tag == "Passed" else "what"
    return_value = dict(x.value[field], place=dict(local=0, projection=[]))
    yield "different variable", x.with_value(**{field: return_value})
    if x.tag == "Passed":
        yield "move claimed", x.with_value(moves=True)
    if x.tag == "Holds":
        yield "owns claimed", x.with_value(owns=True)
    # Preserve even the other type properties and the inner signature.
    # This challenges an overly broad substring match.
    i = proof["place"]["local"]
    ty = proof["ty"]
    for label, other in (
        ("function item", ty + " {f}"),
        ("reference to pointer", "&" + ty),
        ("wrapper around pointer", "std::option::Option<" + ty + ">"),
        ("closure", "{closure@src.rs:1:2}"),
    ):
        b = copy.copy(x.b)
        b.vars = list(b.vars)
        b.vars[i] = dict(b.vars[i], ty=other)
        yield label, x.change(b=b)
