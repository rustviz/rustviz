"""A guard reads a binding through a temporary immutable reference.

Distinguish the source place from the guard slot and from any binding
initialized on success. A failure may enter a different match lane.
"""
from rv3_borrows import edge_matches, issued, issue_store
from rv3_boundaries import edges
from rv3_contact import access_name, column, qualifier
from rv3_end_origins import both_exits, switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, heading, region_path, unique
from rv3_observe import only, quote
from rv3_paths import fits, outcomes, spelling, written_row
from rv3_products import field_of
from rv3_transfers import payload


def origin(b, view):
    event = b.events[view]
    slot = event["place"]
    v = b.v[slot["local"]]
    name = b.root(slot["local"])
    i = only(j for j in b.peers(event["at"], "Borrow") if b.events[j]["store"] == slot)
    if (i is None or slot["projection"] or not name or not v["guard_ref"] or not v["immutable_ref"]
            or only(b.peers(event["at"], "GuardView", slot)) != view):
        return
    q = b.events[i]
    a = issue_store(b, i)
    if (q["loan"] is None or q["kind"] != "Shared" or a is None or issued(b, a) != i
            or b.site(i)["macros"] or b.site(view)["span"] != b.site(i)["span"]):
        return
    x, y = b.site(i)["span"]
    g = only(u for u in b.d.hir["guard"] if u[4] == b.owner and u[7] <= x < y <= u[8])
    binding = only(t for t in b.d.hir["binding"] if t[4] == name and x <= t[0] < t[1] == y)
    if not g or not binding or not any(
            d["place"] == slot and d["name"] == name and g[7] <= d["source"]["span"][0]
            < d["source"]["span"][1] <= g[8] for d in v["names"]):
        return
    arm = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    if not arm or arm[-1] != "match" or arm[8:10] != g[7:9] or not g[8] <= g[0] < g[1] <= arm[0]:
        return
    projection = q["place"]["projection"]
    if len(projection) == 1 and isinstance(projection[0], dict) and "field" in projection[0]:
        if (binding[5] != "value" or binding[0] != x or len(q["fields"]) != 1
                or outcomes(b, q["at"][0])):
            return
        return i, a, g, name, None, None, []
    if projection:
        part = payload(b, i)
        if not part or binding[5] != "value" or binding[0] != x:
            return
        case, pos, variant, field, rest = part
        if pos or rest or q["fields"] != [str(field)]:
            return
        if variant["arity"] > 1:
            label = field_of(case[1] + "(…) in ", str(field))
        elif (case[1] == "Some" and v["ty"] == "&std::string::String"
              and b.v[q["place"]["local"]]["ty"] == "std::option::Option<std::string::String>"):
            label = "the String in "
        else:
            label = "the " + case[1] + " part of "
    else:
        source = q["place"]["local"]
        if v["ty"] != "&" + b.v[source]["ty"] or q["fields"]:
            return
        if binding[5] in ("ref", "mutref"):
            if b.root(source) != name or not any(
                    d["place"] == q["place"] and d["source"]["span"] == [x, y]
                    for d in b.v[source]["names"]):
                return
            name = ""
        elif binding[5] != "value" or binding[0] != x:
            return
        label = ""
        cases = outcomes(b, q["at"][0])
        if not cases and not name:
            return i, a, g, name, label, None, []
        case = only(c for c in cases if c[0] == "variant")
    proof = case and decision(b, *case[2:4])
    if proof and proof[0] == case:
        return i, a, g, name, label, case[1], proof[1]


def selected_lane(b, g, m, arm):
    if not m.lane:
        return True
    outer, *parts = reversed(m.lane.split("/"))
    if outer != f"{g[5]}.{arm}":
        return False
    leg = b.d.legs.get((b.owner, outer))
    return leg and all((parent := b.d.legs.get((b.owner, key)))
                       and parent[0] <= leg[4] < leg[5] <= parent[1] for key in parts)


def start(t, src, name, projected, case, context):
    short = "the guard borrows " + src + " immutably"
    second = quote("You can’t reassign " + src + " during the guard.")
    if name:
        short += " for " + name
        full = (quote("the guard’s immutable borrow of " + src + " for " + name + " prevents reassignment.")
                if projected else [quote(short + "."), second])
        brief = short + ", preventing reassignment."
    else:
        full = [quote(short + "."), second]
        brief = "the guard’s immutable borrow prevents reassigning " + src + "."
    if not case:
        brief = "T" + brief[1:]
        if isinstance(full, str):
            full = "T" + full[1:]
        else:
            full[0] = "T" + full[0][1:]
    return t.match(full, quote(brief), context=context)


def same_edge(b, i, n):
    """Compiler-only shallow checks are not a second shared borrow."""
    end = b.events[n]
    for j in b.peers(end["at"], "LoanEnd", end["place"]):
        if j == n or b.events[j]["successor"] != end["successor"]:
            continue
        fake = only(p for p in b.kind["FakeLoan"] if edge_matches(b, p, j))
        if fake is None or b.rows[fake]["rule"] != "C8" or b.rows[j]["rule"] != "C8":
            return False
        f = b.events[fake]
        if (f["kind"] != "Fake(Shallow)" or f["loan"] is None or f["loan"] == b.events[i]["loan"]
                or not 0 <= f["loan"] < len(b.raw["loans"])
                or any(f[key] != val for key, val in b.raw["loans"][f["loan"]].items())):
            return False
    return edge_matches(b, i, n)


def fallback(b, n, g, m):
    """The false edge resumes matching in the next, unguarded arm."""
    key = (b.owner, f"{g[5]}.{g[6]+1}")
    leg = b.d.legs.get(key)
    if (not m.lane or not leg or leg[-1] != "match" or not selected_lane(b, g, m, g[6]+1)
            or b.d.source[leg[8]:leg[9]] != b"_"
            or any(u[4:7] == (b.owner, g[5], g[6]+1) for u in b.d.hir["guard"])):
        return False
    e = b.events[n]
    k = e["successor"][0]
    rest = b.blocks[k]
    to = only(rest["targets"])
    if (not to or b.pred[k, 0] != {tuple(e["at"])} or not rest["real"] or rest["cleanup"]
            or b.sites[loc(rest["end"])]["span"] != list(g[7:9])
            or tuple(to) not in edges(b, rest["end"])):
        return False
    x, y = b.sites[loc(to)]["span"]
    return leg[0] <= x < y <= leg[1]


def continuing(b, i, t, pair, n, case, src):
    if (not pair or n not in pair or case[:2] != ("bool", False)
            or not (cue := spelling(b, case[2]))):
        return
    later = next(j for j in pair if j != n)
    success = b.events[later]
    opposite = decision(b, case[2], success["at"][0])
    if (not opposite or opposite[0][:2] != ("bool", True)
            or region_path(b, i, [(success["at"][0], 0)], {tuple(success["at"]): later}) != later):
        return
    for left, right in [(cue + " is false", cue + " is true"), ("(" + cue + ") is false", cue)]:
        text = quote("The immutable borrow of " + src + " ends when " + left + " and continues when " + right + ".")
        if last := t.match(text, text, context=lambda m, seq, k, width: not seq[k][0]):
            return last, later


def endings(b, start, g, src, label, hit):
    i = start[0]
    q = b.events[i]
    l = q["place"]["local"]
    pair = both_exits(b, i, g)
    for n in b.kind["LoanEnd"]:
        end = b.events[n]
        x, y = b.site(n)["span"]
        if (b.reasons[n] or b.rows[n]["rule"] or q["loan"] != end["loan"]
                or not g[0] <= x < y <= g[1] or b.site(n)["macros"] or not same_edge(b, i, n)
                or region_path(b, i, edges(b, q["at"]), {tuple(end["at"]): n}) != n):
            continue
        if switch(b, n):
            test = decision(b, end["at"][0], end["successor"][0])
            if not test or test[0][:2] != ("bool", False):
                continue
            context = heading(b, n)
        elif pair and n in pair:
            peer = next(j for j in pair if j != n)
            test = decision(b, b.events[peer]["at"][0], end["at"][0])
            if not test or test[0][:2] != ("bool", True):
                continue
            context = qualifier(b, n, distinguish=True)
        else:
            continue
        def path(m, seq, k, width):
            prefix = seq[k][0]
            return (prefix.startswith("When ") and prefix.endswith(", ") and context(m, seq, k, width)
                    and fits(b, prefix[5:-2].split(" and ")[-1], test[0]))

        stem = quote("the immutable borrow of " + src + " ends")
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
                    or m.line != written_row(b, n) or column(b, l, m, field=True) != label):
                continue
            failed = switch(b, n) and fallback(b, n, g, m)
            if not failed and not selected_lane(b, g, m, g[6]):
                continue
            last = t.match(stem + " here[.]", stem + "[.]", context=path)
            if last and unique(t, last):
                b.record([n], [hit, last], "guard borrow ends on selected outcome",
                         via=[*start, *test[1]])
                break
            if failed and (result := continuing(b, i, t, pair, n, test[0], src)) and unique(t, result[0]):
                b.record([n], [hit, result[0]], "guard borrow ends on failure and continues on success",
                         via=[*start, *test[1], result[1]])
                break


def guard_views(b):
    for view in b.kind["GuardView"]:
        proof = origin(b, view)
        if not proof:
            continue
        i, a, g, name, part, case, via = proof
        l = b.events[i]["place"]["local"]

        def context(m, seq, k, width):
            prefix = seq[k][0]
            if case:
                if not (prefix in (f"In the {case} arm, ", f"When Rust matches {case}, ")
                        or prefix.endswith(" and matching " + case + ", ")
                        or prefix == f"On each pass where matching {case}, "):
                    return False
            elif prefix or not m.lane:
                return False
            return qualifier(b, i)(m, seq, k, width)

        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
                    or not all(written_row(b, j) == m.line for j in (i, a, view))
                    or not selected_lane(b, g, m, g[6]) or not (label := column(b, l, m, field=part is None))):
                continue
            if part is None and access_name(b, i, m) != label:
                continue
            src = (part or "") + label
            hit = start(t, src, name, part != "", case, context)
            if (hit and unique(t, hit)
                    and t.words[0][hit[1][0]][0] == t.words[1][hit[2][0]][0]):
                b.record([i, a, view], [hit], "shared reference for selected guard binding", via=via)
                endings(b, [i, a, view, *via], g, src, label, hit)
                break
