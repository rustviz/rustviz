"""The condition can be carried by a neighbouring clause about the same call."""
from rv3_link_active_inputs import duration, identified
from rv3_link_issuance import at_lender, subject, unique_path
from rv3_link_payloads import agreement
from rv3_link_phases import phases, same_row, uninterrupted
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import check_path


def scope(b, ph, last, t, actor):
    m = t.m
    name = m.column
    fn = ph.invoke.function
    loss = "[Tt]his is the last direct use of the reference in " + quote(name + ".")
    short = "[Ll]ast direct use of " + quote(name + ".")
    start = quote(f"This call borrows {actor} mutably.")
    brief = quote(f"Mutable borrow of {actor} for the call.")
    end = "[Tt]he mutable borrow of " + quote(actor)
    hit = t.match([loss, start, end + quote(f" ends when {fn} returns.")],
                  [short, brief, end + quote(f" ends on return from {fn}.")])
    if agreement(t, hit) is None:
        return
    paths = [tuple(p for p, _ in seq[j:j+width]) for seq, (j, width) in zip(t.words, hit[1:], strict=True)]
    if paths[0] != paths[1]:
        return
    before, during, after = paths[0]
    if during:
        return
    if before:
        if after or before == "On this path, ":
            return
        cue = before
    elif after == "When ? succeeds, " and unique_path(b, ph.reserve, m, ""):
        cue = after
    else:
        return
    if (unique_path(b, ph.reserve, m, cue)
            and all(check_path(b, j, m, cue) for j in (*ph.cuts(), last, ph.end))):
        return hit


def reading(b, i):
    ph = phases(b, i)
    if (not ph or ph.method() or not uninterrupted(b, ph) or same_row(b, i) != [i]
            or duration(b, ph) != "until return"):
        return
    q = b.events[i]
    l = q["place"]["local"]
    last = only(b.peers(q["at"], "ReferenceLastUse", dict(local=l, projection=[])))
    if (q["place"]["projection"] != ["deref"] or last is None or b.events[last]["also_defines"]
            or b.site(last) != b.site(i)):
        return
    for t in b.participants[l]:
        m = t.m
        actor = subject(b, i, m)
        if (not actor or actor != "*" + m.column or not dot(b, i, m) or not identified(b, ph, m)
                or not all(at_lender(b, k, m) for k in (*ph.cuts(), last, ph.end))):
            continue
        if hit := scope(b, ph, last, t, actor):
            return ph, last, hit


def scoped_inputs(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        if proof := reading(b, i):
            ph, last, hit = proof
            b.record([i, ph.store], [hit], "conditional call reservation",
                     via=[ph.activate, ph.move, last, ph.end])
            b.record([ph.activate, ph.move], [hit], "conditional call activation",
                     via=[i, ph.store, last, ph.end])
