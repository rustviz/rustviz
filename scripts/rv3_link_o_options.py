"""Two ends of the same loan on opposite sides of an Option test.

In a let chain a use in a later test is on the success leg of the
first pattern even when it precedes the body of the if. Resolve the
SwitchInt, pattern, payload binding and continuing use independently.
The None dot must account for every loan of that place ending on its
edge. The Some dot has to name each distinct later end.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_contact import access_name, resolved_use
from rv3_end_origins import switch
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, names, region_path, unique
from rv3_link_call_ends import continuous
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_transfers import using


def fixed_input(b, use, place):
    """Follow exact, noninterfering definitions to a constructor or Boolean.

    A fixed value can still have two checked edges. Keep the
    definition chain when a separate claim uses the constructor.
    """
    via = []
    seen = set()
    while use not in seen and place and place["projection"] in ([], ["deref"]):
        seen.add(use)
        l = place["local"]
        j = only(a for a in b.defs[l] if not b.events[a]["place"]["projection"] and b.reaches(a, use))
        if j is None:
            return
        w = b.events[j]
        via.append(j)
        ty = b.v[l]["ty"]
        if erased(w["type"]) != ty:
            return
        agg = w.get("aggregate")
        if (not place["projection"] and w["op"] == "Aggregate" and agg and agg["kind"] == "enum"
                and agg["adt"] == "Option" and ty.startswith("std::option::Option<")
                and (agg["name"], agg["variant"]) in (("Some", 1), ("None", 0))):
            return agg["name"], via
        if place["projection"] and w["op"] == "Ref":
            i = issued(b, j)
            if i is None or b.events[i]["kind"] != "Shared" or b.events[i]["place"]["projection"]:
                return
            use = i
            place = b.events[i]["place"]
        elif w["op"] == "Use":
            if not place["projection"] and ty == "bool" and w["constant"] and w["bool"] is not None:
                return w["bool"], via
            u = using(b, j)
            if u is None or b.events[u]["place"]["projection"] or erased(b.events[u]["type"]) != ty:
                return
            use = u
            place = dict(b.events[u]["place"], projection=place["projection"])
        else:
            return
        via.append(use)


def binding(b, test, case):
    """Read Some.0 on the successful edge into the HIR pattern variable."""
    p = b.events[case[4]]["input"]
    path = p["projection"]
    root = b.v[p["local"]]
    if path == []:
        if not root["ty"].startswith("std::option::Option<"):
            return
    elif not (path == ["deref"] and root["ref"] and root["immutable_ref"]
              and root["ty"].startswith("&std::option::Option<")):
        return
    field = dict(p, projection=[*path, {"downcast": 1}, {"field": 0}])
    j = only(k for k in b.users[p["local"]] if b.events[k]["k"] in READS | {"Borrow"}
             and b.events[k]["place"] == field and not b.site(k)["macros"]
             and test[6] <= b.site(k)["span"][0] < b.site(k)["span"][1] <= test[7]
             and case in outcomes(b, b.events[k]["at"][0]))
    if j is None:
        return
    r = b.events[j]
    a = only(b.peers(r["at"], "Assignment"))
    if a is None:
        return
    w = b.events[a]
    dest = w["place"]
    l = dest["local"]
    key = b.d.by_definition.get((b.body, *b.site(j)["span"]))
    if (not key or key.local != l or key.name != b.root(l) or dest["projection"]
            or not only(x for x in b.d.hir["definition"] if x[4] == b.owner
                        and x[:2] == (key.start, key.stop) and x[-1] == key.name)
            or erased(w["type"]) != b.v[l]["ty"] or w["successor"] is not None):
        return
    if r["k"] == "Borrow":
        if (issued(b, a) != j or r["kind"] != "Shared" or r["store"] != dest
                or not path or root["ty"] != "&std::option::Option<" + b.v[l]["ty"][1:] + ">"):
            return
    elif (w["op"] != "Use" or r["op"] != "Use" or r["ordinal"]
          or erased(r["type"]) != erased(w["type"]) or root["ty"] != "std::option::Option<" + erased(r["type"]) + ">"
          or (r["k"] == "Copy") != r["copy_type"]):
        return
    return [j, a]


def split(b, n):
    e = b.events[n]
    k, z = e["at"][0], e["successor"][0]
    block = b.blocks[k]
    other = only(t for t in block["targets"] if t != e["successor"])
    if (not switch(b, n) or not other or other[1] or b.site(n)["macros"]
            or len(block["targets"]) != 2 or block["targets"] != block["checked_targets"]):
        return
    no = decision(b, k, z)
    yes = decision(b, k, other[0])
    if (not no or not yes or no[0][:2] != ("variant", "None") or yes[0][:2] != ("variant", "Some")
            or yes[1] != no[1]):
        return
    j = yes[0][4]
    values = b.events[j]["variants"]
    if (b.site(j)["macros"] or [(v["index"], v["name"], v["tag"]) for v in values]
            != [(0, "None", "0"), (1, "Some", "1")]):
        return
    test = only(t for t in b.d.hir["test"] if t[4] == b.owner and t[6:8] == tuple(b.site(n)["span"])
                and t[10:12] == tuple(b.site(j)["span"]))
    if not test:
        return
    p = b.events[j]["input"]
    if (not p["projection"] and b.root(p["local"])
            and not resolved_use(b, p["local"], b.site(j)["span"], True)):
        return
    fixed = fixed_input(b, j, p)
    if fixed:
        variant, chain = fixed
        if variant != "Some" or not only(x for x in b.d.hir["application"] if x[4] == b.owner
                                        and x[:2] == tuple(b.site(chain[-1])["span"]) and x[-2:] == (1, "call")):
            return
    if steps := binding(b, test, yes[0]):
        return test, yes[0], [*yes[1], *steps]
    # A unit payload needs no binding read. The discriminant input
    # must be the exact HIR use in the scrutinee.
    if (not p["projection"] and b.v[p["local"]]["ty"] == "std::option::Option<()>"
            and resolved_use(b, p["local"], b.site(j)["span"], True)
            and not any(d[4] == b.owner and test[6] <= d[0] < d[1] <= test[7] for d in b.d.hir["definition"])):
        return test, yes[0], yes[1]


def pair(b, n, case):
    """The second end must be uniquely selected by this Some outcome."""
    e = b.events[n]
    if e["loan"] is None:
        return
    i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
    if i is None:
        return
    q = b.events[i]
    a = issue_store(b, i)
    later = only(j for j in b.kind["LoanEnd"] if j != n and b.events[j]["loan"] == e["loan"]
                 and not b.rows[j]["rule"] and case in outcomes(b, b.events[j]["at"][0]))
    if (a is None or issued(b, a) != i or later is None or q["store"]["projection"]
            or region_path(b, i, [(case[3], 0)], {tuple(b.events[later]["at"]): later}) != later
            or not continuous(b, i, n) or not continuous(b, i, later)):
        return
    return i, a, later


def branch(b, test, m):
    """A failure leg may have no written else. Locate its sibling if."""
    segs = m.lane.split("/")
    owner, _, leg = segs[-1].partition(".")
    body = b.d.legs.get((b.owner, owner + ".0"))
    if (leg != "1" or not b.d.on_branch(m) or not body or body[-1] != "if"
            or body[4:8] not in b.d.hir["if"] or not body[8] <= test[0] < test[1] <= body[9]
            or not test[2] <= m.line <= test[3]):
        return
    for label in reversed(segs[:-1]):
        outer = b.d.legs.get((b.owner, label))
        if not outer or not outer[0] <= body[4] < body[5] <= outer[1]:
            return
    return body, "/".join([*segs[:-1], owner + ".0"])


def following(b, i, n, label, form, test, body, m, lane, via):
    # The pattern read itself, the remaining tests or the positive body.
    x, y = b.site(n)["span"]
    payload = len(via) == 4 and b.events[n]["at"] == b.events[via[-1]]["at"] and test[6] <= x < y <= test[7]
    if b.site(n)["macros"] or not (payload or test[1] <= x < y <= body[9] or body[0] <= x < y <= body[1]):
        return

    def context(mark, seq, k, width):
        prefix = seq[k][0]
        if not prefix and k and not any(p for p, _ in seq[1:k]):
            prefix = seq[0][0]
        return ("Some" in prefix and prefix.startswith(("In the ", "When "))
                and check_path(b, n, mark, prefix))

    for t in b.participants[m.binding.local]:
        z = t.m
        if (z.role != "dot" or z.handle != m.handle or z.endpoints != m.endpoints
                or z.line != written_row(b, n) or z.end != z.line or z.lane != lane
                or z.binding != m.binding or access_name(b, i, z) != label):
            continue
        for suffix in names(b, i, n):
            stem = "[Tt]he " + form + " borrow of " + quote(label + suffix + " ends")
            for tail, terse in end_phrases(b, n):
                hit = t.match(stem + quote(" " + tail + "."), stem + quote(terse + "."), context=context)
                if hit and unique(t, hit):
                    return hit


def group(b, ends, test, case, via):
    parts = [pair(b, n, case) for n in ends]
    if not all(parts):
        return
    forms = {"immutable" if b.events[i]["kind"] == "Shared" else "mutable" for i, _, _ in parts}
    form = only(forms)
    if not form or len({i for i, _, _ in parts}) != len(parts):
        return
    n = ends[0]
    l = b.events[n]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or not m.binding
                or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
                or m.end != m.line or m.line != written_row(b, n) or not (drawn := branch(b, test, m))):
            continue
        labels = {access_name(b, i, m) for i, _, _ in parts}
        label = only(labels)
        if not label:
            continue
        phrase = "The " + form + " borrow of " + label + " ends for None and continues for Some."
        # Identical claims are a multiset. Never infer which loan by order.
        if any(seq.count(("", phrase)) != len(parts) for seq in t.words):
            continue
        rx = [quote(phrase)] * len(parts)
        fail = t.match(rx, rx, context=lambda _, seq, k, w: all(not p for p, _ in seq[k:k+w]))
        if not fail:
            continue
        body, lane = drawn
        hits = [following(b, i, j, label, form, test, body, m, lane, via) for i, _, j in parts]
        if (not all(hits) or any(len({(hit[0], hit[style][0]) for hit in hits}) != len(parts)
                                 for style in (1, 2))):
            continue
        after = [j for _, _, j in parts]
        used = [j for j in after if b.reasons[j]]
        if any(b.reasons[j] and not any(hit in b.conclusions[r][1] for r in b.reasons[j])
               for j, hit in zip(after, hits, strict=True)):
            continue
        steps = [v for i, a, _ in parts for v in (i, a)]
        remaining = [j for j in after if j not in used]
        fixed = fixed_input(b, case[4], b.events[case[4]]["input"])
        if fixed:
            if remaining:
                b.record(remaining, hits, "loan end on Some after a reaching Some constructor",
                         via=[*fixed[1], *via, *steps, *used])
            # Preserve the independent receipt for each later end. The
            # two-way caption itself states the end on the None edge.
            if all(b.reasons[j] for j in after):
                b.record(ends, [fail], "loan ends on checked None edge with a separate Some receipt",
                         via=[*fixed[1], *via, *steps, *after])
            return
        b.record([*ends, *remaining], [fail, *hits],
                 "Option failure and continuing loan ends on opposite legs", via=[*via, *steps, *used])
        return


def run(b):
    seen = set()
    for n in b.kind["LoanEnd"]:
        if n in seen or b.rows[n]["rule"] or b.reasons[n] or not switch(b, n):
            continue
        e = b.events[n]
        l = e["place"]["local"]
        if e["loan"] is None or not b.root(l) or not any("continues for Some." in t.m.words[0]
                                                         for t in b.participants[l]):
            continue
        ends = [j for j in b.peers(e["at"], "LoanEnd", e["place"]) if b.events[j]["successor"] == e["successor"]]
        seen.update(ends)
        if any(b.rows[j]["rule"] or b.reasons[j] for j in ends):
            continue
        if result := split(b, n):
            group(b, ends, *result)
