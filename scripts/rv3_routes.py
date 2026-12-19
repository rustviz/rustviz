"""Distinguish exits and uses on opposite sides of a decision.

Start at a resolved column and source expression or at two distinct NLL
ends. Look for the actual switch predecessors of those effects. This
reads neither the product's arm labels nor its record of witnesses.
"""
from collections import defaultdict
import re

from rv3_inventory import loc
from rv3_observe import Body, only, pointer_targets
from rv3_paths import check_path, cycle, fits, outcomes, shared_break_end, source_arm, spelling


def unique_test(b, code, branch):
    a, z = branch[8:10]
    return only(k for k, data in enumerate(b.blocks)
                if data.get("switch") and data["real"] and not data["cleanup"]
                and tuple(b.sites[loc(data["end"])]["span"]) == (a, z)
                and spelling(b, k) == code)


def exits(b):
    """A single Boolean decision in an if with a written exit."""
    for (body, leg), scope in b.d.legs.items():
        if scope[-1] != "if" or body != b.owner or not leg.endswith(".0"):
            continue
        a, z = scope[:2]
        xs = [(lo, True) for x, y, lo, _, owner, _, target, kind in b.d.hir["jump"]
              if kind == "break" and owner == body and a <= x < y <= z and
              any(c[4:6] == (body, target) and c[0] <= scope[4] < z <= c[1]
                  for c in b.d.hir["cycle"])]
        xs.extend((lo, False) for x, y, lo, _, owner in b.d.hir["leave"]
                  if owner == body and a <= x < y <= z)
        if len(xs) != 1:
            continue
        line, is_break = xs[0]
        code = " ".join(b.d.source[slice(*scope[8:10])].decode().split())
        test = unique_test(b, code, scope)
        if test is None:
            continue
        if is_break:
            if not cycle(b, test):
                continue
        elif not any(app[:2] == scope[8:10] and app[4] == body and app[-1] == "method"
                     for app in b.d.hir["application"]):
            continue
        yield leg, scope, line, is_break, test


def decision(b, m, seq, style, j, case, statement):
    prior = set()
    for lead, text in seq:
        if lead:
            prior.add(lead)
        if not statement(text):
            continue
        # When the viewer joins an end and its succeeding drop under
        # a single condition, check that one condition on both facts.
        if not lead and len(prior) == 1:
            lead = next(iter(prior))
        b.d.stats["sentences checked at conditional exit"] += 1
        match = re.fullmatch(r"(?:On each pass where|When) (.+), ", lead)
        exact = (match and any(fits(b, term, case) for term in match[1].split(" and ")) or
                 case[1] and lead == "In the if " + spelling(b, case[2]) + " branch, ")
        if not exact or not check_path(b, j, m, lead):
            b.d.flag(m, "condition at exit", [j, case, lead], style)


def at_exit(b, leg, scope, line, is_break, test):
    for i in b.kind["DropSite"]:
        op = b.events[i]
        l = op["place"]["local"]
        if op["place"]["projection"] or not b.root(l):
            continue
        cases = outcomes(b, op["at"][0])
        case = only(v for v in cases if v[0] == "bool" and v[2] == test and v[1])
        if not case:
            continue
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or m.line != line or not m.binding or m.binding.name != m.column
                    or not m.lane or m.lane.split("/")[-1] != leg):
                continue
            for style, seq in enumerate(t.words):
                decision(b, m, seq, style, i, case,
                         lambda s: s in (m.column + " goes out of scope.", m.column + " leaves scope."))
    if not is_break:
        return
    # A use in the same iteration can rule out the break. Check its
    # direction separately from that of the exit.
    for i in b.kind["Move"] + b.kind["Borrow"]:
        op = b.events[i]
        l = op["place"]["local"]
        if op["place"]["projection"] or not b.root(l) or b.site(i)["macros"]:
            continue
        x, y = b.site(i)["span"]
        if not scope[5] < x < y or not any(q[0] < scope[4] < x < y <= q[1]
                                          and q[4] == b.owner for q in b.d.hir["cycle"]):
            continue
        cases = outcomes(b, op["at"][0])
        case = only(v for v in cases if v[0] == "bool" and v[2] == test and not v[1])
        if not case or any(v != case and
                           b.sites[loc(b.blocks[v[2]]["end"])]["span"][0] >= scope[5] for v in cases):
            continue
        for t in b.participants[l]:
            m = t.m
            if (m.role not in ("dot", "call") or m.line != b.site(i)["line"]
                    or m.binding.name != m.column or m.lane):
                continue
            for style, seq in enumerate(t.words):
                def described(s):
                    if op["k"] == "Move":
                        return s.startswith((m.column + "’s resource has moved into ",
                                             m.column + " moved into "))
                    return "borrows " + m.column + " " in s or "borrow of " + m.column + " for " in s
                decision(b, m, seq, style, i, case, described)


def end_pair(b, t, l):
    """Check a switch-edge end and a different end on a call's normal
    successor. In particular a cue pointing at the preceding arm fails
    even if that other arm does have an end of this very loan.
    """
    m = t.m
    by_loan = defaultdict(list)
    for i in b.kind["LoanEnd"]:
        e = b.events[i]
        if e["place"] == {"local": l, "projection": []} and e.get("loan") is not None:
            by_loan[e["loan"]].append(i)
    if len(by_loan) != 1:
        return
    pair = next(iter(by_loan.values()))
    if len(pair) != 2 or not all(b.site(i)["line"] == m.line for i in pair):
        return
    a, c = sorted(pair, key=lambda n: not b.blocks[b.events[n]["at"][0]].get("switch"))
    split = b.events[a]["at"][0]
    use = b.events[c]["at"][0]
    to = b.events[a]["successor"][0]
    name = b.blocks[use].get("callee")
    choices = outcomes(b, use)
    branch = only(x for x in choices if x[2] == split and x[3] != to)
    if (not name or not branch or not b.blocks[split].get("switch")
            or b.blocks[use]["end"] != b.events[c]["at"]
            or b.events[c]["successor"] not in b.blocks[use]["targets"]):
        return
    method = re.escape(name.rsplit("::", 1)[-1])
    for style, seq in enumerate(t.words):
        ends = [(lead, text) for lead, text in seq
                if re.search(r"borrow of .+ result ends(?:\.| )", text)]
        if len(ends) != 2:
            continue
        checked = set()
        for lead, text in ends:
            if text.endswith(" ends.") or text.endswith(" ends here."):
                j, edge = a, to
            elif re.search(r"(?:when " + method + r" returns|on return from " + method + r")\.", text):
                j, edge = c, None
            else:
                continue
            variant = only(x[1] for x in outcomes(b, to if j == a else use)
                           if x[0] == "variant" and x[2] == split)
            specific = (lead.startswith("In the ") or variant and
                        lead.endswith(" and matching " + variant + ", "))
            if (j in checked or not specific
                    or not check_path(b, j, m, lead, edge=edge)):
                b.d.flag(m, "distinct arm for loan end", [j, lead, text], style)
            b.d.stats["ends separated by match"] += 1
            checked.add(j)


def shared_scope(b, t):
    m = t.m
    if m.role != "dot" or not m.binding or m.binding.body != b.body:
        return
    sites = [i for i in b.kind["ScopeEnd"] if b.events[i]["place"]["local"] == m.binding.local
             and b.site(i)["line"] == m.line]
    if len(sites) < 2:
        return
    separate = [i for i in sites if shared_break_end(b, i)]
    for style, seq in enumerate(t.words):
        phrases = [prefix for prefix, text in seq if text in (m.column+" goes out of scope.",
                                                                m.column+" leaves scope.")]
        if len(phrases) == 2 and len(separate) == 1:
            other = [i for i in sites if i not in separate]
            if (phrases.count("On either break, ") != 1 or
                    not all(lead and any(check_path(b, i, m, lead) for i in other)
                            for lead in phrases if lead != "On either break, ")):
                b.d.flag(m, "scope on either break", [sites, phrases], style)
            b.d.stats["scope on both breaks"] += 1
        elif "On either break, " in phrases and len(separate) != 1:
            b.d.flag(m, "scope on either break", [sites, phrases], style)


def wildcard_move(b, t, key):
    m = t.m
    if not key or key.body != b.body:
        return
    candidates = [i for i in b.kind["Move"] if b.events[i]["place"] == dict(local=key.local, projection=[])
                  and b.site(i)["line"] == m.line and not b.site(i)["macros"]]
    j = only(candidates)
    if j is None:
        return
    cases = outcomes(b, b.events[j]["at"][0])
    if not source_arm(b, j, m, cases, "_"):
        return
    for style, seq in enumerate(t.words):
        for lead, text in seq:
            if not text.startswith(("move from " + key.name + " to ", key.name + " moved into ",
                                    key.name + "’s resource has moved into ")):
                continue
            b.d.stats["wildcard transfers"] += 1
            if not lead or lead == "On this path, " or not check_path(b, j, m, lead):
                b.d.flag(m, "wildcard transfer path", [j, lead], style)


def inspect(d):
    if not d.hir["jump"] and not d.hir["leave"] and not d.hir["leg"]:
        return
    wildcard = {owner for (owner, _), leg in d.legs.items()
                if leg[-1] == "match" and d.source[leg[8]:leg[9]] == b"_"}
    owner_exit = {q[4] for q in d.hir["jump"] if q[-1] == "break"} | {q[4] for q in d.hir["leave"]}
    candidates = [m for m in d.marks if m.role in ("dot", "call", "arrow") and m.words and any(
        "result ends" in w or owner_exit and ("goes out of scope" in w or "moved into" in w or "borrows " in w)
        or wildcard and ("move from " in w or "moved into" in w) for w in m.words)]
    if not candidates:
        return
    ts = list(pointer_targets(d))
    for raw in d.bodies.values():
        if raw["body"] not in owner_exit | wildcard and not any(
                x.body == raw["body"] for x in d.temp_bindings.values()):
            continue
        b = Body(d, raw, ts)
        for args in exits(b):
            at_exit(b, *args)
        for t in ts:
            m = t.m
            if d.hir["jump"]:
                shared_scope(b, t)
            if m.binding and m.binding.body == b.body and m.role == "dot" and m.handle in d.temp_bindings:
                end_pair(b, t, m.binding.local)
            if b.owner in wildcard and m.role in ("dot", "arrow") and m.endpoints:
                wildcard_move(b, t, m.binding if m.role == "dot" else b.binding(m, m.endpoints[0]))
