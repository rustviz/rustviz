"""A possible release on the holder's dot at a written choice.

Require a real switch and two destinations. The borrow must reach that
switch, die on one edge and survive another. The written holder must be
traceable from the issue. No product edge number or explanation is read.
"""

import re
from evidence import Body, name_id, raw_id
import arm
import calls

title = "release at a choice"


def prove(x):
    if (
        x.group != "release of a loan"
        or x.why not in ("place", "kept", "paths", "until", "how")
        or x.tag != "May"
        or set(x.value) != {"BorrowEnds"}
        or x.when
        or ":dot:" not in x.mid
    ):
        return
    v = x.value["BorrowEnds"]
    if v["branch"] or v.get("last") or len(v["of"]) != 1:
        return
    b = x.b
    source = v["of"][0]
    p = source.get("place")
    if not p or not calls.names(b, source):
        return
    col = x.start.get("Column") if isinstance(x.start, dict) else None
    if not col or col["body"] != b.id or len(col["places"]) != 1:
        return
    target = col["places"][0]
    if target == p or raw_id(x.mid.split("@L")[0]) != name_id(col["label"]):
        return
    if not calls.names(b, dict(place=target, text=col["label"])):
        return
    candidates = []
    for loan in b.raw["loans"]:
        if not b.active(loan["at"]) or loan["place"] != p:
            continue
        mode = (
            "Shared"
            if loan["kind"] == "Shared"
            else "Mutable" if loan["kind"].startswith("Mut") else None
        )
        if not mode or v["how"] != mode:
            continue
        _, links = arm.living(b, loan)
        for event in b.matching("LoanEnd", p):
            if event.get("imaginary") or event["loan"] != loan["loan"]:
                continue
            a, t = tuple(event["at"]), tuple(event["successor"])
            options = arm.forks(b, a)
            if t not in options or b.line(a) != x.row:
                continue
            still = [q for q in options if q != t and (a, q) in links]
            if not still:
                continue
            if not b.code(a).strip():
                continue
            points = arm.backed(b, loan, a, t)
            if not points or arm.remaining(b, loan, a, t):
                continue
            via = arm.holder(b, loan, target, points)
            if not via:
                continue
            candidates.append(
                dict(
                    body=b.id,
                    number=loan["loan"],
                    issue=loan["at"],
                    place=p,
                    holder=via,
                    switch=a,
                    span=b.site(a)["callsite"],
                    ends=t,
                    continues=still,
                )
            )
    # A switch can have several different exits on which this one
    # loan is lost. They prove the same possibility on the same dot.
    if candidates and len({(c["switch"], c["number"]) for c in candidates}) == 1:
        return candidates[0]


def plant(x, proof):
    yield "wrong choice row", x.shift()
    v = x.value["BorrowEnds"]

    def alter(**fields):
        return x.change(value={"BorrowEnds": dict(v, **fields)})

    yield "wrong loan mode", alter(how="Shared" if v["how"] == "Mutable" else "Mutable")
    yield "nonexistent lender", alter(
        of=[dict(place=dict(local=10**9, projection=[]), text="no_lender")]
    )
    yield "identifies a single arm", alter(branch=True)
    yield "names a last use", alter(last=dict(text="someone"))
    missing = dict(x.start["Column"], places=[dict(local=10**9, projection=[])])
    yield "different holder", x.change(start=dict(Column=missing))
    b = x.b

    def change(**fields):
        body = Body(dict(b.raw, **fields), b.src)
        body.captures = b.captures
        return x.change(b=body)

    def at(e):
        return (
            e["k"] == "LoanEnd"
            and e["loan"] == proof["number"]
            and tuple(e["at"]) == proof["switch"]
        )

    yield "no compiler end", change(events=[e for e in b.events if not at(e)])
    template = next(e for e in b.events if at(e))
    extra = [
        dict(template, successor=list(q), imaginary=False) for q in proof["continues"]
    ]
    yield "no surviving exit", change(events=b.events + extra)
