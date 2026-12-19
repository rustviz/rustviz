"""A lexical lifetime can end at a written break or continue.

The compiler still points StorageDead at a brace. Prove the actual
departure first, without consulting the marks. A break writes the
destination of the loop. A continue takes its arm's way back to the
loop header, possibly dropping values across several nested scopes.
"""
from bisect import bisect_right
from collections import defaultdict
import re

from rv3_contact import column
from rv3_departures import routes
from rv3_inventory import loc
from rv3_link_exits import retained
from rv3_observe import READS, WRITERS, only
from rv3_paths import check_path, fits, joint, outcomes, written_row


def normal(b, k):
    bb = b.blocks[k]
    if bb["real"] and not bb["cleanup"]:
        return [p for p in bb["targets"] if not b.blocks[p[0]]["cleanup"]
                and p[0] not in bb.get("invalid", ())]
    return []


def destination(b, n, jump):
    """Check the written keyword, HIR target, label and crossed scope."""
    x, y, row, last, owner, _, target, kind = jump
    if kind not in ("break", "continue") or owner != b.owner or row != last:
        return
    src = b.d.source
    if (not 0 <= x < y <= len(src) or row != bisect_right(b.d.offs, x)
            or last != bisect_right(b.d.offs, y-1)):
        return
    text = src[x:y].decode()
    head = re.match(kind + r"\b(?:\s+('\w+)\b(?!'))?", text)
    if not head or kind == "continue" and head.end() != len(text):
        return
    loops = [r for r in b.d.hir["cycle"] if r[4] == owner and r[0] < x < y < r[1]]
    loop = only(r for r in loops if r[5] == target)
    if not loop:
        return
    if head[1]:
        if not src[loop[0]:loop[1]].startswith(head[1].encode()+b":"):
            return
    elif any(loop[0] < r[0] and r[1] <= loop[1] for r in loops):
        return
    v = b.v[b.events[n]["place"]["local"]]
    a, z = v["source"]["span"]
    finish = b.site(n)
    p, q = finish["span"]
    if not (loop[0] <= a < z <= x < y <= p < q <= loop[1] and src[p:q] == b"}"):
        return
    if finish["lowering"] or finish["span"] != finish["callsite"]:
        if (finish["lowering"] != ["Desugaring(ForLoop)"] or not any(
                r[:2] == tuple(finish["callsite"]) and r[1] == q for r in loops)):
            return
    return loop


def break_value(b, n, jump):
    """Every arrival comes directly from the final write at this break."""
    k, cut = b.events[n]["at"]
    seen = set()
    while k not in seen:
        seen.add(k)
        for pos in reversed(range(cut)):
            ids = list(b.peers([k, pos], WRITERS))
            if not ids:
                continue
            i = only(ids)
            if i is None:
                return
            op = b.events[i]
            site = b.site(i)
            a, z = site["span"]
            if (not jump[0] <= a < z == jump[1] or site["macros"] or site["lowering"]
                    or site["span"] != site["callsite"] or op["place"]["projection"]
                    or op["place"] == b.events[n]["place"]):
                return
            if a == jump[0]:
                if (op["op"] != "Use" or not op["unit"] or not op["constant"]
                        or not re.fullmatch(rb"break(?:\s+'\w+)?", b.d.source[a:z])):
                    return
            elif not re.fullmatch(rb"break(?:\s+'\w+)?\s+", b.d.source[jump[0]:a]):
                return
            return i
        prev = only(b.pred.get((k, 0), ()))
        if not prev or normal(b, prev[0]) != [[k, 0]]:
            return
        k, cut = prev[0], prev[1]+1


def backedge(b, n, loop):
    """No merge, test or new expression between this death and the latch."""
    k, start = b.events[n]["at"]
    seen = set()
    while k not in seen:
        seen.add(k)
        block = b.blocks[k]
        if any(next(b.peers([k, j], WRITERS), None) is not None
               for j in range(start, block["end"][1]+1)):
            return False
        edge = only(normal(b, k))
        if not edge or edge[1]:
            return False
        to = edge[0]
        ending = b.sites[loc(block["end"])]
        if ending["span"] == [0, 0]:
            head = b.sites[loc(b.blocks[to]["end"])]
            return (not ending["macros"] and not head["macros"] and bool(normal(b, to))
                    and tuple(head["span"]) == tuple(head["callsite"]) == loop[:2]
                    and len(b.pred.get((to, 0), ())) > 1)
        if len(b.pred.get((to, 0), ())) != 1:
            return False
        k, start = to, 0
    return False


def arm(b, jump):
    legs = [(part, r) for (owner, part), r in b.d.legs.items()
            if owner == jump[4] and r[0] <= jump[0] < jump[1] <= r[1]]
    return only((part, r) for part, r in legs if not any(
        r[0] < u[0] and u[1] <= r[1] for _, u in legs))


def decisions(b, n, jump):
    """One written test, or both positive selections of a conjunction."""
    info = arm(b, jump)
    if not info or info[1][-1] not in ("if", "else"):
        return
    _, leg = info
    x, y = leg[8:10]
    cases = []
    for case in outcomes(b, b.events[n]["at"][0]):
        kind, value, k, to, _ = case
        s = b.sites[loc(b.blocks[k]["end"])]
        a, z = s["span"]
        if (kind == "bool" and value == (leg[-1] == "if") and not s["macros"]
                and x <= a < z <= y and s["span"] == s["callsite"] and [to, 0] in normal(b, k)):
            cases.append((a, z, case))
    cases.sort()
    if len(cases) == 1 and cases[0][:2] == (x, y):
        return [cases[0][2]]
    if len(cases) != 2 or leg[-1] != "if":
        return
    (a, z, first), (c, d, second) = cases
    if (a == x and d == y and b.d.source[z:c].strip() == b"&&"
            and first[3] == second[2] and list(b.pred.get((second[2], 0), ())) ==
            [tuple(b.blocks[first[2]]["end"])]):
        return [first, second]


def taken(b, n, jump, loop):
    tests = decisions(b, n, jump)
    if not tests:
        return
    _, leg = arm(b, jump)
    if (b.d.source[jump[1]:leg[1]].strip(b" \t\n\r;}") or any(
            r != jump and r[4] == jump[4] and leg[0] <= r[0] < r[1] <= leg[1]
            for r in b.d.hir["jump"]) or not backedge(b, n, loop)):
        return
    k = tests[-1][2]
    return only(b.peers(b.blocks[k]["end"], READS, b.blocks[k]["tested"]))


def route(b, n, candidates):
    for jp in candidates:
        loop = destination(b, n, jp)
        if not loop:
            continue
        witness = break_value(b, n, jp) if jp[-1] == "break" else taken(b, n, jp, loop)
        if witness is not None:
            yield jp, loop, witness


def identified(b, l, m):
    """Use a linked definition or use, or prove the exact iterator intake."""
    key = m.binding
    a, z = b.v[l]["source"]["span"]
    if (not key or key != b.d.chosen.get(m.handle) or (key.body, key.local) != (b.body, l)
            or not a <= key.start < key.stop == z or b.d.source[a:key.start].strip() not in (b"", b"mut")
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return False
    tokens = b.d.tokens[m.handle]
    if (key.start, key.stop) in tokens or any(
            r[4:7] == (b.owner, key.start, key.stop) and r[:2] in tokens for r in b.d.hir["use"]):
        return True
    # Some for bindings have only macro uses, with no code token on
    # this column. Recheck both visible receipts for that Some payload.
    from rv3_transfers import iteration
    w = only(b.defs[l])
    if (tokens or w is None or b.events[w]["k"] != "Assignment"
            or b.events[w]["place"]["projection"] or b.events[w]["op"] != "Use"
            or tuple(b.site(w)["span"]) != (key.start, key.stop)):
        return False
    r = only(b.peers(b.events[w]["at"], READS))
    if r is None:
        return False
    checked = defaultdict(set)
    iteration(b, w, r, checked)
    return any(t.m.role == "dot" and t.m.binding == key and t.m.handle == m.handle
               and t.m.line == key.line and all(any(
                   (b.body, w) in checked[t.target, style, j] and cue == "On each pass, "
                   for j, (cue, _) in enumerate(seq)) for style, seq in enumerate(t.words))
               for t in b.participants[l])


def occurrences(b, n, row, anchor, accepts):
    l = b.events[n]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.line != row or m.end != row or m.endpoints != (m.handle, None)
                or not routes(b.d, b.raw).lane(m, anchor) or not identified(b, l, m)):
            continue
        name = column(b, l, m)
        if not name:
            continue
        refs = []
        cues = []
        for seq, words in zip(t.words, (("goes out of scope.",),
                                       ("leaves scope.", "goes out of scope.")), strict=True):
            positions = []
            cue = ""
            for j, (prefix, text) in enumerate(seq):
                cue = prefix or cue
                if text in [name + " " + suffix for suffix in words] and accepts(m, cue):
                    positions.append((j, cue))
            if len(positions) != 1:
                break
            pos, cue = positions[0]
            refs.append([pos, 1])
            cues.append(cue)
        if len(refs) == 2 and cues[0] == cues[1]:
            yield (t.target, *refs), name


def receipt(b, n, jp, loop, ends):
    def accepts(m, cue):
        if not cue:
            return len(ends) == 1
        if cue == "On this path, ":
            where = arm(b, jp)
            if not where or where[0] not in m.lane.split("/") or not decisions(b, n, jp):
                return False
        if not check_path(b, n, m, cue):
            return False
        terms = re.fullmatch(r"(?:When |On each pass where )(.+), ", cue)
        if terms and (tests := decisions(b, n, jp)):
            if not fits(b, terms[1].split(" and ")[-1], tests[-1]):
                return False
        if terms and " and " in terms[1]:
            # Don't combine a stale decision from an earlier loop with
            # a test of a possibly reassigned value in this loop.
            local = [c for c in outcomes(b, b.events[n]["at"][0])
                     if loop[0] <= b.sites[loc(b.blocks[c[2]]["end"])]["span"][0] < jp[0]]
            return joint(b, local, terms[1].split(" and "))
        return True

    return only(occurrences(b, n, jp[2], jp[:2], accepts))


def record(b, n, part, via, why, rows=None):
    if not b.reasons[n]:
        b.record([n], [part[0]], "scope end " + why, via=via, rows=rows)
    if proof := retained(b, n, part):
        drop, runtime, hit = proof
        if (b.events[drop]["drop_live"] and not b.rows[runtime]["rule"]
                and not b.reasons[drop] and not b.reasons[runtime]):
            b.record([drop, runtime], [hit], "retained drop " + why, via=[*via, n], rows=rows)


def jumps(b):
    from rv3_link_jump_drops import jump_drops
    from rv3_link_fallthrough import fallthrough
    from rv3_placement import separate
    candidates = [jp for jp in b.d.hir["jump"] if jp[4] == b.owner
                  and b.d.source[jp[0]:jp[1]].startswith((b"break", b"continue"))]
    if not candidates:
        return
    # Two older attempts may have cited the identical brace. Reject
    # ambiguous citations before deciding which ends still need proof.
    # Body.prove also checks separation after all new citations.
    separate(b)
    for n in b.kind["ScopeEnd"]:
        e = b.events[n]
        l = e["place"]["local"]
        if (e["place"]["projection"] or not b.v[l]["user"] or b.v[l]["guard_ref"]
                or b.rows[n]["rule"] or b.site(n).get("ends_slot") != l or b.site(n)["macros"]
                or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]):
            continue
        ends = [j for j in b.users[l] if b.events[j]["k"] == "ScopeEnd"]
        found = only(route(b, n, candidates))
        if not found:
            if len(ends) == 2 and not b.reasons[n]:
                fallthrough(b, n, next(i for i in ends if i != n), candidates)
            continue
        jp, loop, witness = found
        if jp[2] == written_row(b, n) or any(
                other != jp and other[2] == jp[2] for other in candidates):
            continue
        part = receipt(b, n, jp, loop, ends)
        if part:
            why = "at written " + jp[-1]
            record(b, n, part, [witness], why, {jp[2]: why})
    jump_drops(b, candidates)
