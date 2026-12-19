"""Read an ordinary end of storage next to an explicit early departure.

Exactly two normal-path StorageDead sites use the final brace. Only one
can be reached by falling through. Account for every return that feeds
the other site before using the plain statement at the end of the body.
"""
import re

from rv3_contact import anchors, on_site
from rv3_departures import routes
from rv3_link_branch_ends import decision, unique
from rv3_link_exits import arrival, endpoint, subject
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_o_reused import from_entry
from rv3_link_o_sharedclose import partition
from rv3_link_payloads import agreement
from rv3_observe import WRITERS, only, quote
from rv3_paths import check_path, outcomes
from rv3_scopes import scope


def route(b, i, j):
    e, f = b.events[i], b.events[j]
    l = e["place"]["local"]
    k = e["at"][0]
    loc = b.site(i)
    if (e["place"] != f["place"] or not endpoint(b, i) or not endpoint(b, j)
            or loc != b.site(j) or b.source(i, "span") != "}" or not b.defs[l]
            or any(b.events[w]["place"]["projection"] for w in b.defs[l])
            or not only(h for h in b.d.hir["body"] if h[4] == b.owner and h[1] == loc["span"][1])
            or not from_entry(b, k) or not from_entry(b, f["at"][0])):
        return
    rt = routes(b.d, b.raw)
    exits = rt.origins(f["at"])
    if (rt.origins(e["at"]) != {None} or not exits or None in exits
            or not (path := arrival(b, i)) or path[2] is not None or partition(b, l, i, j)):
        return
    cases = outcomes(b, k)
    if not cases:
        return
    via = list(b.defs[l])
    for case in cases:
        gate = decision(b, *case[2:4])
        if not gate or gate[0] != case or not selection(b, case):
            return
        via.extend(gate[1])
    return via, sorted(exits, key=lambda d: d.write)


def writer(b, dep):
    j = only(b.peers(dep.write, WRITERS, dict(local=0, projection=[])))
    if j is None or not from_entry(b, dep.write[0]):
        return
    site = b.site(j)
    a, z = dep.span
    marker = "question" if dep.residual else "leave"
    hir = only(h for h in b.d.hir[marker] if h[4] == b.owner and h[:2] == dep.span)
    if (not hir or hir[3 if dep.residual else 2] != dep.line or site["macros"]
            or site["span"] != site["callsite"] or not a <= site["span"][0] < site["span"][1] <= z):
        return
    if dep.residual:
        if (not b.d.source[a:z].endswith(b"?") or site["lowering"] != ["Desugaring(QuestionMark)"]
                or b.events[j]["k"] != "CallResult" or b.blocks[dep.write[0]].get("lang") != "FromResidual"
                or b.events[j]["callee"] != "std::ops::FromResidual::from_residual"):
            return
    elif site["lowering"] or not b.d.source[a:z].startswith(b"return"):
        return
    return j


def reading(b, i, hit, dep=None):
    if not hit:
        return
    t = b.by_target[hit[0]]
    m = t.m
    if (m.hit and subject(b, i, m) and m.line == m.end and b.d.on_branch(m)
            and b.binding(m, m.handle) == m.binding and binding(b, m.binding, b.events[i]["place"]["local"])
            and unique(t, hit) and agreement(t, hit) is not None):
        # A short scope statement can follow the conditional drop on
        # this dot. Verify that heading even if it was not repeated.
        headings = [next((p for p, _ in reversed(seq[:at+1]) if p), "")
                    for seq, (at, _) in zip(t.words, hit[1:], strict=True)]
        if (headings[0] == headings[1] and headings[0] != "On this path, "
                and check_path(b, i, m, headings[0], dep)):
            return m


def ordinary(b, i):
    for t, label in anchors(b, b.events[i]["place"]["local"]):
        if t.m.lane or not on_site(b, i, t.m):
            continue
        name = quote(label)
        for long, short in ((name + r" goes out of scope\.", name + r" leaves scope\."),
                            ("The scope for " + name + r" ends here\.", "End of scope for " + name + r"\.")):
            hit = t.match(long, short, context=lambda m, seq, pos, size: not seq[pos][0])
            if hit and reading(b, i, hit):
                yield hit, t.m


def proof(b, i, j, via, exits):
    found = only(ordinary(b, i))
    if not found:
        return
    first, anchor = found
    refs = [first]
    if len(exits) > 1:
        from rv3_scope_returns import split_end
        mixed, hit = split_end(b, j, frozenset(exits))
        if mixed:
            if (not hit or hit[0] != first[0] or anchor.lane != b.d.stroke_lanes.get(anchor.id, "")
                    or any(a+n != k for (a, n), (k, _) in zip(first[1:], hit[1:], strict=True))):
                return
            # This single two-sentence receipt covers both groups. Keep
            # the same HIR and return-place requirements for every exit.
            for dep in exits:
                w = writer(b, dep)
                if w is None or dep.line >= anchor.line:
                    return
                via.append(w)
            return [first, hit]
    for dep in exits:
        w = writer(b, dep)
        if w is None or dep.line >= anchor.line:
            return
        hit = scope(b, j, dep, [i, j])
        m = reading(b, j, hit, dep)
        if (not m or m.handle != anchor.handle or m.binding != anchor.binding or first == hit
                or m.line not in (anchor.line, dep.line) or m.lane != b.d.stroke_lanes.get(m.id, "")):
            return
        if m.line == anchor.line:
            seq = b.by_target[hit[0]].words
            for words, (at, _) in zip(seq, hit[1:], strict=True):
                cue, text = words[at]
                rows = {b.d.physical.get(int(r)) for r in re.findall(r"\bL(\d+)\b", cue + text)}
                if (not cue or "return" not in cue + text or rows != {d.line for d in exits}
                        or len(exits) > 1 and not cue.startswith("On early return at ")):
                    return
        if hit not in refs:
            refs.append(hit)
        via.append(w)
    return refs


def run(b):
    for i in b.kind["ScopeEnd"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        l = b.events[i]["place"]["local"]
        j = only(n for n in b.users[l] if n != i and b.events[n]["k"] == "ScopeEnd")
        if j is None or not (path := route(b, i, j)):
            continue
        via, exits = path
        if refs := proof(b, i, j, via, exits):
            b.record([i], refs, "ordinary storage end beside separate return notices", via=[j, *via],
                     rows={dep.line: "checked early exit of this storage" for dep in exits})
