"""An iterator item destroyed by a residual inside a try block.

Check the move into the for binding and a contrasting move out on
Continue. Both physical branches have to lead to the same verified
column as the item receipt, even when the item token has no hyperlink.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import column, on_site
from rv3_link_o_cycles import header
from rv3_link_o_projections import binding
from rv3_link_o_questionends import branch, failure_lane
from rv3_link_o_residualdrops import destruction, failure
from rv3_link_o_tempends import checked
from rv3_link_phases import input_call
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row
from rv3_transfers import noncopy, payload, using


def moves(b, n, w, lap, success):
    """String moved from the precise next result and into drop on success."""
    p = b.events[n]["place"]
    l = p["local"]
    enter = using(b, w)
    x = only(u for u in b.users[l] if b.events[u]["k"] == "Move")
    if (enter is None or x is None or not (field := payload(b, enter)) or field[0] != lap
            or field[1] or field[3] or field[4] or b.events[enter]["fields"] != ["0"]
            or b.events[enter]["place"]["projection"] != [{"downcast": 1}, {"field": 0}]
            or b.site(enter) != b.site(w) or not b.reaches(w, n) or not b.reaches(w, x)):
        return
    ex = b.events[x]
    put = only(b.peers(ex["at"], "Assignment"))
    if (put is None or b.site(put) != b.site(x) or using(b, put) != x or ex["place"] != p or ex["fields"]
            or not all(noncopy(b.events[i]) for i in (x, enter)) or ex["at"][0] != success[3]
            or not checked(b, success[3]) or success not in outcomes(b, ex["at"][0])
            or not all(b.events[i]["op"] == "Use" and erased(b.events[i]["type"]) == b.v[l]["ty"]
                       for i in (enter, w, x, put))):
        return
    arg = sole(b, put, {"Move"})
    if arg is None or not noncopy(b.events[arg]) or not (c := input_call(b, put, arg)):
        return
    if (c.block["callee"] == "std::mem::drop" and c.target() == "drop" and c.args == {1: arg}
            and checked(b, c.block["end"][0]) and c.written[-1] == "call"
            and b.site(x)["span"] == b.site(x)["callsite"] and not b.site(x)["macros"]):
        return enter, x, put, arg, c.result


def anchors(b, l, w, x, loop, m):
    key = m.binding
    v = b.v[l]
    pat = v.get("pattern")
    h = m.handle
    if (not binding(b, key, l) or not pat or pat["lowering"] != ["Desugaring(ForLoop)"]
            or pat["macros"] or pat["span"] != [key.start, key.stop] or tuple(pat["callsite"]) != loop[:2]
            or v["source"] != b.site(w) or v["source"]["span"] != pat["span"] or key.line != loop[2]
            or b.d.declared.get(h) != [key] or b.d.chosen.get(h) != key
            or only(k for k, name in b.d.columns.items() if name == key.name) != h
            or only(b.d.bindings[key.name]) != key or b.source(w) != key.name):
        return
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and u[5:7] == (key.start, key.stop))
    if (not use or use[-1] != key.name or list(use[:2]) != b.site(x)["span"] or b.source(x) != key.name
            or not loop[0] < key.start < key.stop < use[0] < use[1] < loop[1]
            or not key.line < m.line < use[2] or any(k != h and {(key.start, key.stop), use[:2]} & links
                                                    for k, links in b.d.tokens.items())):
        return
    # A continuous segment from the binding splits at this question.
    if not any(s.handle == h and s.role == "line" and s.line == key.line and s.end == m.line
               and not s.lane for s, _ in b.d.strokes):
        return
    return key.name


def dot(b, t, key, lane, line):
    m = t.m
    return (m.role == "dot" and m.hit and m.line == m.end == line and m.lane == lane
            and m.endpoints == (m.handle, None) and m.symbols == (key.name, "") and m.binding == key
            and column(b, key.local, m) == key.name and b.d.stroke_lanes.get(m.id, "") == lane)


def witnesses(b, n, c, loop, w, x):
    l = b.events[n]["place"]["local"]
    a, z = c.site["span"]
    text = b.d.source[a:z].decode()
    if not text.endswith("?") or not text[:-1].isidentifier():
        return
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or not m.lane or not m.lane.endswith(".0") or not failure_lane(b, m, c)
                or not (label := anchors(b, l, w, x, loop, m))):
            continue
        key = m.binding
        if not dot(b, t, key, m.lane, c.site["line"]):
            continue
        head = "When " + text + " fails, "
        hit = read(t, head, [label + " goes out of scope.", "Its resource is dropped."],
                   [label + " goes out of scope.", "Resource dropped."])
        if not hit or not check_path(b, n, m, head):
            continue
        start = only(u for u in b.participants[l] if dot(b, u, key, "", key.line))
        positive = m.lane[:-1] + "1"
        # This move is written AFTER the question, in the same MIR
        # block as the Continue payload. Its column must run from the
        # actual fork to the use on that precise continuation stroke.
        yes_leg = only(r for r in b.d.hir["lowered"] if r[4] == b.owner and r[7:9] == (a, z)
                       and r[-2:] == ("question", "Continue"))
        if (not yes_leg or f"{yes_leg[5]}.{yes_leg[6]}" != positive or yes_leg[:2] != (a, z)
                or not z < b.site(x)["span"][0] or not any(s.handle == m.handle and s.role == "branch_line"
                    and s.lane == positive and s.line == m.line and s.end == written_row(b, x)
                    for s, _ in b.d.strokes)):
            continue
        dest = only(u for u in b.participants[l] if dot(b, u, key, positive, written_row(b, x)))
        if (not start or not dest or start.m.handle != m.handle or dest.m.handle != m.handle
                or not on_site(b, w, start.m) or not b.d.on_branch(dest.m)):
            continue
        yes = "When " + text + " succeeds, "
        entry = read(start, "On each pass, ", [label + " now owns the String moved from the iterator’s next item."],
                     [label + " gets the String moved from the iterator’s next item."])
        out = read(dest, yes, [label + "’s resource has moved into drop.", "You can’t use " + label + "."],
                   [label + " moved into drop.", "Unusable."])
        if entry and out and check_path(b, w, start.m, "On each pass, ") and check_path(b, x, dest.m, yes):
            yield [hit, entry, out]


def run(b):
    if not b.d.hir["question"] or not b.d.hir["cycle"]:
        return
    for n in b.kind["DropSite"]:
        e = b.events[n]
        l = e["place"]["local"]
        site = b.site(n)
        if (b.reasons[n] or b.rows[n]["rule"] or site["lowering"] != ["Desugaring(ForLoop)"]
                or b.v[l]["ty"] != "std::string::String" or not (close := destruction(b, n))
                or not (question := branch(b, n))):
            continue
        c, case, via = question
        info = failure(b, n, c, False)
        w = only(b.defs[l])
        cases = outcomes(b, e["at"][0])
        if (w is None or not info or info[1] != case or len(cases) < 2 or cases[-1] != case
                or b.events[via[-1]]["callee"] != "std::ops::try_trait::residual_into_try_type"
                or b.events[w]["place"] != e["place"] or cases[-2][:2] != ("variant", "Some")):
            continue
        lap = cases[-2]
        data = header(b, lap)
        if not data or not data[1]:
            continue
        loop, _, prior = data
        if (site["span"] != [loop[1]-1, loop[1]] or tuple(site["callsite"]) != loop[:2]
                or b.source(n, "span") != "}" or not loop[0] < c.site["span"][0] < c.site["span"][1] < loop[1]
                or not (pair := moves(b, n, w, lap, info[0]))):
            continue
        hits = only(witnesses(b, n, c, loop, w, pair[1]))
        if hits:
            b.record([n, *close], hits, "iterator item destroyed on question failure", via=[*via, *prior, w, *pair])
