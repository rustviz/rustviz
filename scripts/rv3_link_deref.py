"""A reference supplied to Deref, or via Deref to a named method.

A Deref caption identifies the result of that conversion. The later
aggregate operand, argument or borrow is a different event. For a
method that borrows a Vec via a slice there need not be a separate
DerefMut caption. In that case require the *entire* receiver chain,
through the activated slice borrow to that call, with no other uses.
"""
from dataclasses import dataclass
import re

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_inventory import region_points
from rv3_link_address import formal, reaches_call
from rv3_link_issuance import paired, reference, subject
from rv3_link_phases import input_call, reservation
from rv3_observe import only, quote
from rv3_paths import written_row


@dataclass
class Coercion:
    first: int
    store: int
    adjustment: tuple
    moved: int
    result: int
    target: str
    mutable: bool

    def steps(self):
        return self.first, self.store, *self.adjustment, self.moved, self.result


def includes(b, n, where):
    e = b.events[n]
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    return tuple(b.events[where]["at"]) in region_points(regions.get(str(e["region"]), ""))


def conversion(b, n):
    e = b.events[n]
    if e.get("callee") not in ("std::ops::Deref::deref", "std::ops::DerefMut::deref_mut"):
        return
    mutable = e["callee"] == "std::ops::DerefMut::deref_mut"
    c = call(b, n)
    if (not c or c.result != n or c.block.get("call_source") != "OverloadedOperator"
            or not c.block.get("method") or e["arity"] != 1 or set(c.args) != {1}
            or c.site["macros"] or c.site["callsite"] != c.site["span"]):
        return
    m = c.args[1]
    read = b.events[m]
    a = b.definition(m)
    if (a is None or sole(b, a) != m or read["k"] != "Move" or not read["move_out"]
            or read["copy_type"] == mutable or read["type"] != b.events[a]["type"]):
        return
    i = issued(b, a)
    arg = c.block["arguments"][0]
    if (i is None or reference(b, i) != a or not includes(b, i, n)
            or (b.events[i]["kind"] == "Shared") == mutable or arg["macros"]
            or arg["span"] != arg["callsite"] or arg["span"] != b.site(i)["span"]
            or b.site(i)["macros"] or not reaches_call(b, i, c)):
        return
    # The destination type is not enough to infer the incoming type.
    src = erased(read["type"])
    ref = "&mut " if mutable else "&"
    if src.startswith(ref + "std::vec::Vec<") and src.endswith(">"):
        target = "[" + src[len(ref + "std::vec::Vec<"):-1] + "]"
    elif not mutable and src == "&std::string::String":
        target = "str"
    else:
        return
    r = e["place"]["local"]
    v = b.v[r]
    if (e["place"]["projection"] or not b.scratch(r) or only(b.defs[r]) != n
            or not v["ref"] or v["immutable_ref"] == mutable or v["copy_type"] == mutable
            or v["ty"] != erased(e["type"]) or v["ty"] != ref + target):
        return
    p = b.events[i]["place"]
    adjustment = ()
    if b.scratch(p["local"]):
        # &s before the implicit borrow for the conversion. Both
        # instructions must name the very same address expression.
        stage = only(b.defs[p["local"]])
        if (stage is None or mutable or p["projection"] != ["deref"] or sole(b, stage) != i
                or b.events[stage]["op"] != "Ref" or b.events[stage]["auto_ref"]
                or erased(b.events[stage]["type"]) != src or b.site(stage)["span"] != arg["span"]
                or not only(x for x in b.d.hir["address"] if x[4] == b.owner and list(x[:2]) == arg["span"])):
            return
        root = issued(b, stage)
        if (root is None or reference(b, root) != stage or b.events[root]["kind"] != "Shared"
                or not includes(b, root, n)):
            return
        adjustment = (i, a)
        i, a = root, stage
        p = b.events[i]["place"]
    if not b.root(p["local"]) or written_row(b, i) != written_row(b, n):
        return
    # Check the source place against its declared MIR type as well as
    # the type of the reference actually moved into the trait method.
    ty = b.v[p["local"]]["ty"]
    if p["projection"] == ["deref"] and ty.startswith("&"):
        if mutable and not ty.startswith("&mut "):
            return
        ty = ty.removeprefix("&mut ") if ty.startswith("&mut ") else ty[1:]
    elif p["projection"]:
        return
    if src != ref + ty:
        return
    return Coercion(i, a, adjustment, m, n, target, mutable)


def consumer(b, q):
    """One more Ref, exactly through the return place, to a written call."""
    j = sole(b, q.result, {"Reservation" if q.mutable else "Borrow"})
    if j is None:
        return
    r, e = b.events[q.result], b.events[j]
    if (e["place"] != dict(r["place"], projection=["deref"])
            or b.site(j)["span"] != b.site(q.first)["span"] or b.site(j)["macros"]
            or b.site(j)["span"] != b.site(j)["callsite"]):
        return
    if q.mutable:
        phase = reservation(b, j)
        if not phase or not phase.method():
            return
        stage, moved, c = phase.store, phase.move, phase.invoke
        steps = phase.cuts()
    else:
        stage = reference(b, j)
        if stage is None or not b.events[stage]["auto_ref"] or e["kind"] != "Shared":
            return
        moved = sole(b, stage, {"Move"})
        if moved is None or not b.events[moved]["move_out"] or not b.events[moved]["copy_type"]:
            return
        c = input_call(b, stage, moved)
        steps = (j, stage, moved)
    if (not c or erased(b.events[stage]["type"]) != erased(r["type"])
            or not includes(b, q.first, c.result) or not includes(b, j, c.result)
            or not reaches_call(b, j, c) or written_row(b, j) != written_row(b, moved)):
        return
    return c, b.events[moved]["ordinal"], steps


def as_method(b, q, t, label, c, pos, via):
    """The borrow of the vector supplies the receiver of a slice method."""
    if (pos != 1 or not q.target.startswith("[") or q.adjustment
            or c.written[-1] != "method" or not c.block.get("method") or c.target() != c.function
            or c.block["callee"] != "core::slice::<impl [T]>::" + c.function
            or c.site["span"] != b.site(q.result)["span"]
            or not all(b.rows[j]["rule"] == "C8" for j in via)):
        return
    if q.mutable:
        ex = quote(f"{c.function} borrows {label} mutably.")
        br = "[Mm]" + quote(f"utable borrow of {label} for {c.function}.")
    elif label.startswith("*"):
        ex = quote(f"{c.function} reborrows {label} immutably.")
        br = "[Ii]" + quote(f"mmutable reborrow of {label} for {c.function}.")
    else:
        ex = quote(f"{c.function} reborrows the slice from {label} immutably.")
        br = "[Ii]" + quote(f"mmutable reborrow of the slice from {label} for {c.function}.")
    hit = paired(b, q.first, t, ex, br)
    if hit:
        b.record(q.steps(), [hit], "vector borrowed through its slice for the method", via=[*via, c.result])
        return True


def couple(b, q, t, a, z, ex, br, others=()):
    """A condition can introduce both halves of one conversion.

    Match the two consecutive clauses as one unit, including the
    named destination that distinguishes two borrows of &*x.
    """
    hit = paired(b, q.first, t, [a, ex], [z, br], distinguished=others)
    if not hit or any(seq[i+1][0] for seq, (i, _) in zip(t.words, hit[1:], strict=True)):
        return
    if others:
        for words, dest in zip(t.words, (ex, br), strict=True):
            if sum(bool(re.fullmatch(dest, text)) for _, text in words) != 1:
                return
    return hit


def as_str(b, q, t, label, calls, c, pos, via):
    if q.target != "str" or b.site(q.result)["span"] != b.site(q.first)["span"]:
        return
    others = set()
    if q.adjustment:
        dest = formal(b, c, pos)
        if not dest or c.written[-1] != "call" or c.block.get("method"):
            return
        for other, use in calls:
            if (other.adjustment and other.target == "str" and use and use[0].result == c.result
                    and use[1] != pos and formal(b, c, use[1]) not in (None, dest)):
                others.add(other.first)
        dest += " in " + c.function
        if label.startswith("*"):
            first = quote(f"Rust takes an immutable reference to {label} and makes an immutable reborrow for the conversion.")
            short = quote(f"{label} borrowed (immutable), then reborrowed for the conversion (immutable).")
        else:
            first = quote(f"Rust borrows {label} immutably, then reborrows it for the conversion.")
            short = "[Ii]" + quote(f"mmutable borrow of {label}, then reborrow for the conversion.")
        ex = quote(f"{dest} receives an immutable reborrow of the str reached through {label}.")
    else:
        if (not label.startswith("*") or c.written[-1] != "method" or c.target() != c.function
                or pos != 2 or c.block["callee"] != "std::string::String::push_str"):
            return
        dest = c.function
        verb = "reborrow" if b.events[q.first]["loan"] is None else "borrow"
        first = quote(f"Rust {verb}s {label} immutably to dereference it.")
        short = "[Ii]" + quote(f"mmutable {verb} of {label} for dereferencing.")
        ex = quote(f"{dest} reborrows the str reached through {label} immutably.")
    br = "[Ii]" + quote(f"mmutable reborrow of the str reached through {label} for {dest}.")
    hit = couple(b, q, t, first, short, ex, br, others)
    if hit:
        b.record([*q.steps(), *via], [hit], "String dereferenced for the named str argument", via=[c.result])
        return True


def explicit(b, q, t, label):
    if q.mutable or b.site(q.first)["span"] != b.site(q.result)["span"]:
        return
    phrase = quote(f"an immutable reference to {q.target}.")
    ex = quote(f"Rust calls Deref on {label} and gets ") + phrase
    br = quote(f"Deref on {label} returns ") + phrase
    # A receipt for the converted result does not say that the input
    # loan has started. Require the latter statement independently.
    if q.adjustment:
        a = "[Tt]" + quote(f"he immutable borrow of {label} starts here.")
        z = quote(f"{label} borrowed (immutable).")
    else:
        a = quote(f"Rust borrows {label} immutably to dereference it.")
        z = "[Ii]" + quote(f"mmutable borrow of {label} for dereferencing.")
    hit = couple(b, q, t, a, z, ex, br)
    if hit:
        proof = [hit]
    else:
        start = paired(b, q.first, t, a, z)
        result = paired(b, q.first, t, ex, br)
        if not start or not result:
            return
        proof = [start, result]
    b.record(q.steps(), proof, "Deref receives its borrowed input and returns a reference")
    return True


def dereferences(b):
    calls = []
    for n in b.kind["CallResult"]:
        if b.reasons[n] or b.rows[n]["rule"] or not (q := conversion(b, n)):
            continue
        calls.append((q, consumer(b, q)))
    for q, tail in calls:
        l = b.events[q.first]["place"]["local"]
        for t in b.participants[l]:
            label = subject(b, q.first, t.m, roles=("dot", "call"))
            if label and (explicit(b, q, t, label) or tail and (
                    as_method(b, q, t, label, *tail) or as_str(b, q, t, label, calls, *tail))):
                break
