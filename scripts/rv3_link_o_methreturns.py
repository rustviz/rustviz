"""A mutable method borrow explicitly limited to the successful return.

Reconstruct the receiver argument from the reservation and the activation
from the call. Require the exported exit of this same live loan at the
normal successor. Read both the dot and the coincident method caption.
"""
from rv3_contact import on_site
from rv3_link_active_inputs import duration, identified, words
from rv3_link_call_ends import continuous
from rv3_link_issuance import subject
from rv3_link_o_redeclarations import noted
from rv3_link_phases import phases, same_row, uninterrupted
from rv3_link_shared_receivers import receipt
from rv3_link_string_calls import STRING, evidence
from rv3_link_updates import dot
from rv3_observe import only


def method(b, ph):
    i = ph.reserve
    q = b.events[i]
    c = ph.invoke
    result = b.events[c.result]
    ref, move = b.events[ph.store], b.events[ph.move]
    ty = b.v[q["store"]["local"]]["ty"]
    fn = c.function
    arity = {"push": 2, "push_str": 2, "clear": 1}.get(fn)
    if (not arity or not ph.method() or c.written[2] != c.written[3]
            or not result["unit"] or result["type"] != "()" or result["callee"] != c.block["callee"]
            or not c.written[-2] == result["arity"] == len(c.block["arguments"]) == arity
            or c.block["arguments"][0] != b.site(i) or b.site(i)["lowering"]
            or b.site(ph.store) != b.site(i) or b.site(ph.move) != c.site
            or ref["fields"] or ref["unsize_slice"] or move["fields"] or ref["repr"] != move["repr"]
            or same_row(b, i) != [i] or not uninterrupted(b, ph)
            or not continuous(b, i, ph.end) or duration(b, ph) != "until return"):
        return False
    if ty == "&mut " + STRING:
        return result["callee"] == STRING + "::" + fn
    return (ty.startswith("&mut std::vec::Vec<") and fn == "push"
            and result["callee"] == "std::vec::Vec::<T, A>::push")


def plain(b, ph, t):
    i = ph.reserve
    m = t.m
    actor = subject(b, i, m)
    if not actor or not identified(b, ph, m):
        return
    call = only(a for a in b.lines[m.line] if a.m.role == "call" and a.m.handle == m.handle)
    if not call:
        return
    a = call.m
    if (a.symbols != m.symbols or a.endpoints != m.endpoints
            or a.column != m.column or a.end != m.line or a.words != m.words
            or not all(on_site(b, j, a) for j in ph.cuts())):
        return
    if not a.binding:
        # The pointer reader disambiguates a shared handle only on its
        # dot. Require the same unique token resolution on this row.
        # Check the duplicate caption and cite just the bound dot.
        if (a.lane or m.lane or m.handle in b.d.chosen or m.handle in b.addressed
                or b.binding(a, a.handle) != m.binding
                or b.d.shared.get((a.handle, a.line)) != m.binding):
            return
        return words(b, ph, t, actor, "until return")
    if a.binding != m.binding:
        return
    hits = [words(b, ph, g, actor, "until return") for g in (t, call)]
    if all(hits):
        return [h[0] for h in hits]


def receipts(b, ph):
    # A projected or branch-specific String receiver can require a
    # separate Box origin or the exact switches selecting a compound if.
    for hits, via in evidence(b, ph):
        yield hits, [n for n in via if n != ph.end]
    i = ph.reserve
    q = b.events[i]
    if q["fields"] or q["place"]["projection"]:
        return
    for t in b.participants[q["place"]["local"]]:
        if not all(dot(b, j, t.m) for j in ph.cuts()):
            continue
        if b.raw["kind"] == "Closure":
            if found := receipt(b, ph, t):
                yield found[0], [ph.invoke.result]
        elif hits := plain(b, ph, t):
            yield hits, [ph.invoke.result]


def bounded(b, hits):
    for pos, ex, br in hits:
        original = b.by_target[pos]
        m = original.m
        t, _ = noted(b, original, m.binding)
        if not t:
            return False
        tails = (" until the call returns.", " until return.")
        if t is not original:
            tails = tuple(tail + " " + seq[-1][1] for tail, seq in zip(tails, original.words, strict=True))
        if (not all(x == [0, 1] for x in (ex, br)) or any(len(seq) != 1 for seq in t.words)
                or t.words[0][0][0] != t.words[1][0][0] or t.words[0][0][0] == "On this path, "
                or not all(text.endswith(tail) for text, tail in zip(m.words, tails, strict=True))
                or b.d.stroke_lanes.get(m.id, "") != m.lane or m.role == "call" and m.lane):
            return False
    return True


def run(b):
    missing = {b.events[n]["loan"] for n in b.kind["LoanEnd"] if not b.rows[n]["rule"] and not b.reasons[n]}
    for i in b.kind["Reservation"]:
        if b.events[i]["loan"] not in missing:
            continue
        ph = phases(b, i)
        if (not ph or ph.end is None or b.reasons[ph.end] or not method(b, ph)):
            continue
        proof = only((hits, via) for hits, via in receipts(b, ph) if bounded(b, hits))
        if proof:
            hits, via = proof
            b.record([ph.end], hits, "mutable method loan ends on the normal return",
                     via=[*ph.cuts(), *via])
