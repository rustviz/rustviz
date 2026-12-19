"""A guard created by a call on a reference, then lent to a second method."""
from dataclasses import dataclass

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import on_site
from rv3_guards import guard_user
from rv3_link_address import reaches_call
from rv3_link_arguments import temporary
from rv3_link_branch_products import continues, record
from rv3_link_deref import includes
from rv3_link_index_receivers import consumer, same_loan
from rv3_link_issuance import paired, reference, subject
from rv3_link_payloads import agreement
from rv3_link_phases import input_call, returning
from rv3_link_updates import dot, say
from rv3_observe import only, quote


@dataclass(frozen=True)
class Adjustment:
    result: int
    loan: int
    op: tuple
    mutable: bool


def captions(b, c, end, method, kind, how):
    """The glyph links the HIR call to the arrow. Only the arrow says what the loan does."""
    g = c.result
    marks = b.overlays[1, b.events[g]["place"]["local"]]
    fn = only(t for t in marks if temporary(b, c, t.m))
    if not fn:
        return
    for t in marks:
        m = t.m
        if (m.role != "arrow" or m.endpoints != fn.m.endpoints or m.symbols != fn.m.symbols
                or m.line != m.end or m.line != fn.m.line or m.lane != fn.m.lane
                or not on_site(b, g, m) or not on_site(b, end, m)):
            continue
        head = quote(f"{c.function} returns a temporary {kind} guard.")
        tail = quote(f"That borrow ends when {method} returns.")
        hit = say(b, g, t, [head, quote(f"Rust borrows this guard {how}."), tail],
                  [head, quote(f"Rust borrows the guard {how}."), tail])
        if hit and all(not any(p for p, _ in seq[i+1:i+n]) for seq, (i, n)
                       in zip(t.words, hit[1:], strict=True)):
            yield hit, agreement(t, hit)


def receipts(b, orig, c, via, cue, method, how, adj):
    for t in b.participants[b.events[orig]["place"]["local"]]:
        m = t.m
        label = subject(b, orig, m)
        if (not label or label != "*" + m.column
                or m.column != m.binding.name or b.source(orig) != m.column
                or not {tuple(b.site(orig)["span"]), (m.binding.start, m.binding.stop)} <= b.d.tokens[m.handle]
                or b.source(c.result) != f"{m.column}.{c.function}()"
                or not all(dot(b, n, m) for n in via)):
            continue
        start = paired(b, orig, t, quote(f"{c.function} reborrows {label} immutably."),
                       "[Ii]mmutable reborrow of " + quote(f"{label} for {c.function}."))
        if agreement(t, start) != cue:
            continue
        access = "*" + b.source(c.result)
        hit = t.match(quote(f"{method} reborrows {access} {how}."), adj + quote(f" reborrow of {access} for {method}."))
        if (continues(t, hit, cue) and all(a + 1 == z for (a, _), (z, _) in zip(start[1:], hit[1:], strict=True))):
            yield start, hit


def lend(b, c):
    g = c.result
    e = b.events[g]
    if (set(c.args) != {1} or c.function not in ("borrow", "borrow_mut") or not c.block["method"]
            or e["callee"] != c.block["callee"] or e["callee"] != "std::cell::RefCell::<T>::" + c.function
            or not c.written or c.written[-1] != "method" or c.target() != c.function):
        return
    read = c.args[1]
    a = b.definition(read)
    if (a is None or sole(b, a, {"Move"}) != read or not b.events[read]["copy_type"]
            or not b.events[read]["move_out"] or not b.events[a]["auto_ref"]
            or b.events[read]["fields"] or b.site(read) != c.site):
        return
    orig = issued(b, a)
    if (orig is None or reference(b, orig) != a or b.events[orig]["kind"] != "Shared"
            or not same_loan(b, b.events[orig]) or b.events[orig]["place"]["projection"] != ["deref"]
            or not reaches_call(b, orig, c) or input_call(b, a, read) != c):
        return
    ty = b.v[b.events[orig]["place"]["local"]]["ty"]
    base = "&std::cell::RefCell<"
    if not ty.startswith(base) or not ty.endswith(">") or erased(b.events[a]["type"]) != ty:
        return
    payload = ty[len(base):-1]
    mutable = c.function == "borrow_mut"
    kind, how, adj, prefix = (("RefMut", "mutably", "[Mm]utable", "&mut ") if mutable
                              else ("Ref", "immutably", "[Ii]mmutable", "&"))
    guard = f"std::cell::{kind}<'_, {payload}>"
    v = b.v[e["place"]["local"]]
    i = sole(b, g, {"Borrow"})
    if (i is None or not v["needs_drop"] or v["ty"] != guard or erased(e["type"]) != guard
            or not same_loan(b, b.events[i]) or b.events[i]["place"] != e["place"]
            or b.events[i]["kind"] != ("Mut { kind: Default }" if mutable else "Shared")
            or b.site(i) != c.site or b.events[i]["fields"]):
        return
    j = reference(b, i)
    if j is None or b.events[j]["auto_ref"] or erased(b.events[j]["type"]) != prefix + guard:
        return
    flow = guard_user(b, i, j, mutable, g)
    if not flow or flow[-1]:
        return
    move, d, end, _, _ = flow
    arg, result = b.events[move], b.events[d]
    conversion = call(b, d)
    if (not conversion or not conversion.block["method"] or conversion.block["callee"] != result["callee"]
            or arg["k"] != "Move" or not arg["move_out"] or arg["copy_type"] == mutable
            or arg["fields"] or b.site(move) != b.site(d) or arg["type"] != b.events[j]["type"]
            or not includes(b, i, d) or not reaches_call(b, i, conversion)
            or erased(result["type"]) != prefix + payload
            or b.v[result["place"]["local"]]["ty"] != prefix + payload):
        return
    # The same dereferenced receiver check as after an overloaded index.
    use = consumer(b, Adjustment(d, i, c.written, mutable))
    if not use:
        return
    cuts, _, invoke = use
    if (returning(b, i, invoke) != end or b.site(d)["span"] != invoke.site["span"]
            or b.site(d)["macros"] or b.site(d)["span"] != b.site(d)["callsite"]):
        return
    notice = only(captions(b, c, end, invoke.function, kind, how))
    if not notice:
        return
    receipt, cue = notice
    via = [orig, a, read, g, i, j, move, d, *cuts, invoke.result, end]
    evidence = only(receipts(b, orig, c, via, cue, invoke.function, how, adj))
    if evidence:
        record(b, [g, j, move, d], [receipt, *evidence], "temporary guard reborrowed by a method through a reference", via)


def guard_methods(b):
    for g in b.kind["CallResult"]:
        if (b.events[g]["callee"] or "").startswith("std::cell::RefCell::<T>::borrow"):
            c = call(b, g)
            if c:
                lend(b, c)
