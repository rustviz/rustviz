"""A named value selected for one field of a tuple argument.

Each incoming path needs its own source dot and the matching function
glyph. The common Move into the tuple is covered only by all incoming
sources together. A position does not account for other fields.
"""
from rv3_calls import call
from rv3_contact import anchors, column, on_site, resolved_use
from rv3_link_branch_products import condition, record
from rv3_link_conditional_moves import writers
from rv3_link_consumed import match_arm
from rv3_link_joined_values import condition as split_condition
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_tuple_payloads import transfer
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_observe import READS, only, quote
from rv3_paths import outcomes, written_row
from rv3_receipts import inputs
from rv3_results import parameter
from rv3_transfers import noncopy, tuple_fields, using


def argument(b, n):
    e = b.events[n]
    if (e["op"] != "Call" or not noncopy(e) or e["fields"] or b.body != b.owner
            or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]):
        return
    pair = tuple_fields(e["type"])
    if not pair or outcomes(b, e["at"][0]):
        return
    c = call(b, n)
    pos = e["ordinal"]
    if (not c or not c.written or c.args.get(pos) != n or c.written_position(pos) != (1, 1)
            or c.site != b.site(n) or c.site["macros"] or c.site["lowering"]
            or not tuple(c.site["span"]) == tuple(c.site["callsite"]) == c.written[:2]
            or c.target() != c.function):
        return
    arg = c.argument(pos - 1)
    written = c.block["arguments"][pos - 1]
    if (not arg or written["macros"] or written["lowering"] or written["line"] != arg[2]
            or not written["span"] == written["callsite"] == list(arg[:2])):
        return
    i = transfer(b, n, arg[:2])
    if i is None:
        return
    a = b.events[i]
    shape = a.get("aggregate")
    if (not shape or (shape["kind"], shape["arity"]) != ("tuple", 2)
            or a["op"] != "Aggregate" or a["successor"] is not None or a["fields"]
            or a["unsize_slice"] or a["repr"] != e["repr"]
            or outcomes(b, a["at"][0]) or not inputs(b, i)):
        return
    if c.written[-1] == "method":
        if pos != 2 or not c.block.get("method"):
            return
        goal = c.function + "’s argument"
    else:
        name = parameter(c, pos)
        if pos != 1 or not name or c.block.get("method"):
            return
        goal = name + " in " + c.function
    return i, pair, c, goal


def branch(b, span, a):
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == span]
    case = only(outcomes(b, b.events[a]["at"][0]))
    if not case or case[0] != "bool" or len(legs) != 2:
        return
    _, yes, k, _, _ = case
    split = b.blocks[k]
    test = only(b.peers(split["end"], READS))
    if test is None:
        return
    e = b.events[test]
    if (e["place"] != split["tested"] or e["op"] != "SwitchInt"
            or not e["copy_type"] or e["type"] != "bool" or e["ordinal"] != 0):
        return
    if all(h[-1] == "match" for h in legs):
        arm = only(match_arm(b, a))
        if not arm or arm[1] != test or not only(h for h in b.d.hir["match"] if h[:2] == span):
            return
        if any(g[4:6] == legs[0][4:6] for g in b.d.hir["guard"]):
            return
        return arm[0], test, yes, []
    match = split_condition(b, k, yes, b.site(a)["span"], legs)
    start = b.definition(test)
    if (not match or match[2] != 2 or start is None or e["k"] != "Move"
            or not e["move_out"] or b.site(start) != b.site(test)):
        return
    return ("When " + match[0] + ", " if yes else "In the else branch, "), test, yes, [start]


def glyph(b, c, j, s, name):
    fn = c.function
    l = b.events[j]["place"]["local"]
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "fn" or m.lane or m.line != m.end or m.line != s.m.line
                or m.binding or m.column or m.symbols != (name, fn)
                or m.endpoints != (s.m.handle, None) or column(b, l, m, 0) != name
                or not on_site(b, c.result, m) or not on_site(b, j, m)
                or m.words != [fn, fn] or c.written[6:8] not in b.d.tokens.get(m.handle, ())):
            continue
        apps = [h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == m.line
                and h[6:8] in b.d.tokens[m.handle]]
        if apps == [c.written] and (hit := t.match(quote(fn), quote(fn))):
            yield hit


def sent(b, a, cue, goal, c, n):
    j = using(b, a)
    if j is None:
        return
    e = b.events[j]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    if (p["projection"] or e["fields"] or not noncopy(e) or not b.root(l) or not v["user"]
            or v["guard_ref"] or v["copy_type"] or v["ref"] or v["ty"] != e["type"]
            or v["needs_drop"] != e["repr"]["glue"] or e["type"] != b.events[n]["type"]
            or not e["repr"] == b.events[n]["repr"] == b.events[a]["repr"]
            or b.site(j) != b.site(a) or not path_to(b, a, n)
            or not resolved_use(b, l, b.site(j)["span"], True)
            or only(q for q in b.users[l] if b.events[q]["k"] == "Move"
                    and written_row(b, q) == written_row(b, j)) != j):
        return
    # The joined loss is true only if the same value reaches the
    # split and the other arm leaves the source alone.
    start = only(b.defs[l])
    if (start is None or b.events[start]["place"] != p or not b.reaches(start, j)
            or b.events[start]["type"] != v["ty"] or not b._reaches(start, n, sibling=lambda h: h == j)):
        return
    for s, name in anchors(b, l):
        m = s.m
        if (name != b.root(l) or m.symbols != (name, "") or m.lane or not dot(b, j, m)
                or not dot(b, n, m) or not condition(b, j, m, cue)
                or origin(b, j, m, m.binding) is not False):
            continue
        term = "resource" if v["needs_drop"] else "value"
        ex = [f"this provides the value moved from {name} for {goal}.",
              f"{name} may have been moved out.", "Only some incoming paths leave it initialized, so you can’t read it.",
              f"{name}’s {term} has moved.", f"You can’t use {name}."]
        brief = [f"the value moved from {name} supplies {goal}.",
                 f"{name} isn’t initialized on every path because of a possible move.",
                 f"{name} moved.", "Unusable."]
        hit = s.match(list(map(quote, ex)), list(map(quote, brief)))
        if (not hit or [h for h, _ in s.words[0][:5]] != [cue, "At the join, ", "", cue, ""]
                or [h for h, _ in s.words[1][:4]] != [cue, "At the join, ", cue, ""]
                or hit[1:] != ([0, 5], [0, 4])):
            continue
        logo = only(glyph(b, c, j, s, name))
        if logo:
            yield j, l, hit, logo, start


def selected(b, i, n, c, goal):
    span = member(b, i, n)
    if not span or b.site(n) != b.site(i):
        return
    starts = writers(b, n, span)
    if not starts or len(starts) != 2:
        return
    results = []
    for a in starts:
        path = branch(b, span, a)
        if not path:
            return
        cue, test, yes, prior = path
        product = only(sent(b, a, cue, goal, c, n))
        if not product:
            return
        j, l, hit, logo, start = product
        if not b.reaches(start, test):
            return
        results.append((test, yes, l, j, a, hit, logo, [*prior, start]))
    left, right = results
    if left[0] != right[0] or left[1] == right[1] or left[2] == right[2]:
        return
    refs = [hit for data in results for hit in data[5:7]]
    if len({hit[0] for hit in refs}) != 4:
        return
    return [*left[3:5], *right[3:5], n], refs, [left[0], *left[7], *right[7]]


def tuple_arguments(b):
    for q in b.kind["Move"]:
        found = argument(b, q)
        if not found:
            continue
        i, pair, c, dest = found
        for pos, n in inputs(b, i).items():
            if b.rows[n]["rule"] or b.reasons[n] or b.events[n]["type"] != pair[pos]:
                continue
            ordinal = ("first", "second")[pos]
            part = selected(b, i, n, c, f"the {ordinal} field of {dest}")
            if part:
                ids, refs, via = part
                record(b, ids, refs, "conditional choice of a tuple argument field", [*via, i, q, c.result])
