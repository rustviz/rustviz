"""Two writes of a shared reference and its two successive call inputs.

On a combined hover require both receipt sequences, the intervening
reassignment and two distinct last uses. Prove both orders together.
Do not claim the loans, their ends or the uses of the holder.
"""
from collections import defaultdict

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import on_site, resolved_use
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference, subject
from rv3_link_o_readargs import doubles, route
from rv3_link_o_repeated import linear
from rv3_link_o_repointed import pair, version, witnesses
from rv3_link_prepared_refs import anchored
from rv3_observe import only
from rv3_paths import written_row
from rv3_writes import written


def transfer(b, l, n):
    """The reaching assignment is &source with a hidden shared reborrow."""
    steps = version(b, n, l)
    if not steps or len(steps) != 4:
        return
    w, src, i, a = steps
    if b.events[i]["k"] != "Borrow" or b.events[src]["k"] != "Move":
        return
    edit = written(b, w)
    inp = route(b, i)
    if (not edit or edit[-1] != "assign" or not inp or inp[0] != "successive"
            or not b.reaches(w, i) or inp[2][:2] != [i, a] or len(inp[2]) != 3
            or not resolved_use(b, l, list(edit[6:8]), True)
            or b.site(w)["span"] != list(edit[:2]) or b.site(src) != b.site(w)):
        return
    _, formal, seq, c = inp
    moved = seq[2]
    e = b.events[src]
    stage = b.definition(src)
    if (stage is None or sole(b, stage) != src or e["place"] != b.events[stage]["place"]
            or not e["copy_type"] or not e["move_out"] or e["fields"]
            or e["type"] != b.events[stage]["type"] or e["op"] != "Use"
            or b.events[w]["unsize_slice"] or b.events[w]["auto_ref"]):
        return
    relay = issued(b, stage)
    if (relay is None or reference(b, relay) != stage or b.events[relay]["loan"] is not None
            or b.events[relay]["place"]["projection"] != ["deref"]
            or b.events[relay]["fields"] or b.events[relay]["kind"] != "Shared"
            or any(b.rows[k]["rule"] != "C8" for k in (relay, stage))):
        return
    slot = b.events[relay]["place"]["local"]
    tmp = only(b.defs[slot])
    if tmp is None or only(b.users[slot]) != relay or not b.reaches(tmp, relay):
        return
    borrow = issued(b, tmp)
    if borrow is None or reference(b, borrow) != tmp:
        return
    q = b.events[borrow]
    origin = q["place"]["local"]
    s = b.site(borrow)
    block, point = q["at"]
    if (q["loan"] is None or q["kind"] != "Shared" or q["fields"] or q["place"]["projection"]
            or not b.root(origin) or b.v[origin]["ref"]
            or s["span"] != list(edit[10:12]) or s["lowering"] or s["macros"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:4] == edit[10:14])
            or b.source(borrow) != "&" + b.root(origin) or not b.reaches(stage, src)
            or b.events[stage]["at"] != [block, point+1] or b.events[w]["at"] != [block, point+2]
            or not all(b.site(k) == s for k in (tmp, relay, stage))
            or not all(b.events[k]["auto_ref"] for k in (tmp, stage, a))
            or not all(erased(b.events[k]["type"]) == b.v[l]["ty"] for k in (tmp, stage, src, w, a, moved))
            or b.v[l]["ty"] != "&" + b.v[origin]["ty"]):
        return
    ends = []
    for loan in (borrow, i):
        end = only(k for k in b.peers(b.events[moved]["at"], "LoanEnd")
                   if b.events[k]["successor"] == b.events[c.result]["successor"] and continuous(b, loan, k))
        if end is None:
            return
        ends.append(end)
    ids = [tmp, src, w, a, moved]
    via = [borrow, relay, stage, i, n, c.result, *ends]
    return origin, edit, (formal, seq, c), ids, via


def lender(b, l, line, paths):
    """Two loans of the same referent, ended at different call returns."""
    name = b.root(l)
    method = paths[0][2][-1].target()
    for t in b.participants[l]:
        m = t.m
        if (m.line != line or m.lane or not anchored(b, m) or m.symbols[0].partition("@")[0] != name
                or m.symbols[1] or any(subject(b, via[0], m) != name or not on_site(b, via[-2], m)
                                       or (edit[10]+1, edit[11]) not in b.d.tokens[m.handle]
                                       for _, edit, _, _, via in paths)):
            continue
        starts = [f"The immutable borrow of {name} starts here.", f"{name} borrowed (immutable)."]
        stops = [f"The immutable borrow of {name} ends when {method} returns.",
                 f"The immutable borrow of {name} ends on return from {method}."]
        positions = []
        for seq, start, stop in zip(t.words, starts, stops, strict=True):
            js = [k for k, (_, word) in enumerate(seq) if word in (start, stop)]
            if (len(js) != 4 or js != [0, 1, len(seq)-2, len(seq)-1]
                    or [seq[j] for j in js] != [("", start), ("", stop)] * 2):
                break
            positions.append(js)
        if len(positions) == 2:
            yield [(t.target, [a, 2], [z, 2]) for a, z in zip(positions[0][::2], positions[1][::2], strict=True)]


def readings(b, l, ns, line, paths):
    orig = paths[0][0]
    calls = [r[2] for r in paths]
    lasts = only(witnesses(b, ns, l, line))
    both = only(doubles(b, l, line, calls))
    start = only(lender(b, orig, line, paths))
    if not lasts or not both or not start:
        return
    t = b.by_target[lasts[0][0]]
    m = t.m
    name, owner = b.root(l), b.root(orig)
    formal, _, c = calls[0]
    y = c.target()
    glyph = only(u for u in b.lines[line] if u.m.role == "call" and u.m.handle == m.handle)
    if (not glyph or m.lane or m.symbols[0].partition("@")[0] != name or m.symbols[1]
            or not anchored(b, m) or any(p[0] != t.target for p in lasts + both[1])
            or not all(edit[6:8] in b.d.tokens[m.handle] and on_site(b, ids[2], m)
                       and on_site(b, ids[-1], glyph.m) for _, edit, _, ids, _ in paths)):
        return
    ex = [f"{name} now holds an immutable reference.", f"{name} receives an immutable reference to {owner}."]
    br = [f"{name} gets an immutable reference.", f"Store an immutable reference to {owner} in {name}."]
    first = [f"This is the last direct use of the current reference in {name} before reassignment.",
             f"Last direct use of the current reference in {name} before reassignment."]
    last = [f"This is the last direct use of the reference in {name}.", f"Last direct use of {name}."]
    read = [f"{formal} receives an immutable reborrow of *{name}.", f"Immutable reborrow of *{name} for {formal}."]
    ends = [f"The immutable reborrow through {name} ends when {y} returns.",
            f"The immutable reborrow through {name} ends on return from {y}."]
    for j, intro in enumerate([ex, br]):
        words = intro + [first[j], read[j], ends[j]] + intro + [read[j], last[j], ends[j]]
        if t.words[j] != [("", s) for s in words] or glyph.words[j] != t.words[j]:
            return
    return start + [(t.target, [0, 5], [0, 5]), (t.target, [5, 5], [5, 5]),
                    (glyph.target, [3, 1], [3, 1]), (glyph.target, [7, 1], [7, 1])]


def proofs(b):
    grouped = defaultdict(list)
    for n in b.kind["ReferenceLastUse"]:
        grouped[b.events[n]["place"]["local"], written_row(b, n)].append(n)
    for (l, line), ns in grouped.items():
        if (len(ns) != 2 or not b.v[l]["immutable_ref"] or not b.root(l)
                or b.v[l]["arg"] or not pair(b, *ns, l)):
            continue
        paths = [transfer(b, l, n) for n in ns]
        if (not all(paths) or paths[0][0] != paths[1][0]
                or b.events[paths[0][-1][0]]["loan"] == b.events[paths[1][-1][0]]["loan"]
                or not linear(b, paths[0][-1][5], paths[1][-1][0])):
            continue
        ids = paths[0][-2] + paths[1][-2]
        via = paths[0][-1] + paths[1][-1]
        if len(set(ids+via)) == len(ids+via) and (hits := readings(b, l, ns, line, paths)):
            yield ids, hits, via


def repeated_references(b):
    for ids, hits, via in proofs(b):
        if not any(b.rows[j]["rule"] for j in ids):
            b.record(ids, hits, "shared reference assigned then passed twice on one straight path", via=via)
