"""Trace displayed trait-object claims from their final typed assignment.

An identity cast between two trait objects can be preceded by a real
unsizing. Read all the intervening temporaries, moves and reborrows.
No producer explanations, IDs or cast classifications are read here.
"""
import re

from rv3_borrows import erased, issue_store
from rv3_contact import column, on_site
from rv3_observe import Body, only


def plain(ty):
    # The debug type of an MIR occurrence spells out the existential
    # object lifetime. The type of the local omits that region.
    ty = erased(ty or "")
    return re.sub(r"\(dyn (.+) \+ '_\)", r"dyn \1", ty)


def resolved(b, index):
    p = b.events[index]["place"]
    name = b.root(p["local"])
    if not name:
        return
    lo, hi = b.site(index)["span"]
    return only(k for k in b.d.bindings[name]
                if (k.body, k.local) == (b.body, p["local"])
                and any(lo <= x < y <= hi and u[4:7] == (b.owner, k.start, k.stop)
                        and u[-1] == name for u in b.d.hir["use"] for x, y in [u[:2]]))


def referenced(b, n):
    e = b.events[n]
    if e.get("op") != "Ref" or e["k"] != "Assignment":
        return
    return only(i for i in b.peers(e["at"], "Borrow") if issue_store(b, i) == n)


def application(b, n, expected):
    e = b.events[n]
    if e["k"] == "CallResult" and e.get("callee") == expected:
        span = tuple(b.site(n)["span"])
        return only(app for app in b.applications[span] if app[-2] == 1)


def source(b, n, ty):
    """Walk from a named assignment or return slot to the unsized input."""
    converted = False
    seen = set()
    while n not in seen:
        seen.add(n)
        e = b.events[n]
        p = e["place"]
        if (p["projection"] or b.rows[n]["lane"] != "normal" or plain(e.get("type")) != ty
                or b.v[p["local"]]["ty"] != ty):
            return
        if application(b, n, "std::boxed::Box::<T>::new"):
            if converted and ty.startswith("std::boxed::Box<"):
                yield "the result of Box::new", True, n, None
            return
        if application(b, n, "std::convert::AsRef::as_ref"):
            arg = only(b.peers(e["at"], {"Copy", "Move"}))
            j = b.definition(arg) if arg is not None else None
            i = referenced(b, j) if j is not None else None
            if (i is not None and not converted and ty.startswith("&dyn ")
                    and b.events[i]["kind"] == "Shared" and b.events[i]["place"]["projection"] == ["deref"]
                    and (key := resolved(b, i))):
                yield "an immutable reference to the target of as_ref’s result", False, n, key
            return
        if e["k"] != "Assignment":
            return
        if e["op"] in {"Cast", "Use"}:
            a = only(b.peers(e["at"], {"Move", "Copy"}))
            if a is None:
                return
            x = b.events[a]
            if x["place"]["projection"] or x.get("op") != e["op"]:
                return
            prior = plain(x["type"])
            if prior != ty:
                if (converted or e["op"] != "Cast" or "dyn " in prior or "dyn " not in ty):
                    return
                converted = True
            if (e["op"] == "Use" and x["k"] == "Move" and not converted
                    and prior.startswith("std::boxed::Box<dyn ") and (key := resolved(b, a))
                    and b.v[key.local]["ty"] == prior):
                yield "the value moved from " + key.name, False, a, None
                return
            n = b.definition(a)
            if n is None:
                return
            ty = prior
            continue
        i = referenced(b, n)
        if i is None or not ty.startswith("&"):
            return
        q = b.events[i]
        mutable = ty.startswith("&mut ")
        if q["kind"] != ("Mut { kind: Default }" if mutable else "Shared"):
            return
        place = q["place"]
        l, path = place["local"], place["projection"]
        if key := resolved(b, i):
            if path in ([], ["deref"]):
                src = "a mutable reference to " if mutable else "an immutable reference to "
                if path == ["deref"]:
                    if b.v[l]["ty"] != ty:
                        return
                    src += "*"
                yield src + key.name, converted, i, None
            return
        if not b.scratch(l) or path != ["deref"]:
            return
        prev = only(b.defs[l])
        if prev is None or not b.reaches(prev, i):
            return
        n = prev


def claims(b, m):
    for n in b.kind["Assignment"]:
        e = b.events[n]
        l = e["place"]["local"]
        if (e["op"] not in {"Use", "Cast"} or e["place"]["projection"]
                or not on_site(b, n, m) or m.end != m.line):
            continue
        ty = plain(e["type"])
        if ty.startswith("std::boxed::Box<dyn "):
            obj = "a boxed trait object"
        elif ty.startswith("&dyn "):
            obj = "an immutable trait object reference"
        elif ty.startswith("&mut dyn "):
            obj = "a mutable trait object reference"
        else:
            continue
        dest = "the return value" if not l else column(b, l, m)
        if not dest or (l and m.role != "dot"):
            continue
        for name, unsize, start, receiver in source(b, n, ty):
            if not l:
                if receiver:
                    if m.role not in {"dot", "call"} or column(b, receiver.local, m) != receiver.name:
                        continue
                elif m.role != "fn" or not on_site(b, start, m):
                    continue
            if unsize:
                phrase = f"{name} to {obj} for {dest}."
                expected = "This converts " + phrase, "Convert " + phrase
            else:
                text = f"For {dest}, {name} is already {obj}."
                expected = text + " Rust checks its lifetime.", text
            yield b.body, n, start, unsize, expected


def inspect(d):
    marks = [m for m in d.marks if m.hit and any(
        "trait object" in s or "Rust checks its lifetime." in s for s in m.words)]
    if not marks:
        return
    bodies = [Body(d, raw, []) for raw in d.bodies.values()
              if any(e.get("op") == "Cast" and "dyn " in (e.get("type") or "") for e in raw["events"])]
    for m in marks:
        options = [c for b in bodies for c in claims(b, m)]
        c = only(options)
        if (not c or any(words.count(expected) != 1 or words.count("trait object") != 1
                         for words, expected in zip(m.words, c[-1]))):
            d.flag(m, "trait object conversion or lifetime", options)
        else:
            d.stats["trait object unsizing" if c[3] else "trait object lifetime"] += 1
