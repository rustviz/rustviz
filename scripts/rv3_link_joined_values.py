"""Several String operands reach the same assignment after a join.

Match each condition to the tested bool and the HIR leg, including a
fallthrough after a conditional exit. Both break operands of a loop
must target this loop. A label on an outer block is not interchangeable.
"""
from rv3_calls import call
from rv3_contact import resolved_use
from rv3_link_branch_products import continues
from rv3_link_destructure import alternatives
from rv3_link_nested import ordinary
from rv3_link_selected import dots
from rv3_link_updates import dot
from rv3_link_whole_writes import edge, token
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_transfers import noncopy, using
from rv3_writes import written


def condition(b, split, yes, span, legs):
    test = b.blocks[split]["tested"]
    if not test or test["projection"] or not b.scratch(test["local"]):
        return
    w = only(b.defs[test["local"]])
    n = using(b, w) if w is not None else None
    if n is None:
        return
    r = b.events[n]
    p = r["place"]
    site = b.site(n)
    if (r["at"][0] != split or b.events[w]["place"] != test or b.events[w]["type"] != "bool"
            or r["k"] != "Copy" or not r["copy_type"] or r["type"] != "bool" or p["projection"]
            or site["macros"] or site["span"] != site["callsite"]
            or not resolved_use(b, p["local"], site["span"], True)):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == site["span"])
    if not use or b.source(n) != use[-1]:
        return
    key = b.d.by_definition.get((b.body, *use[5:7]))
    if (not key or key.local != p["local"] or key.name != use[-1]
            or not only(h for h, k in b.d.chosen.items() if k == key and b.d.columns[h] == key.name
                        and use[:2] in b.d.tokens[h])):
        return
    group = sorted([h for h in legs if h[11:13] == use[:2]], key=lambda h: h[6])
    if ([h[-1] for h in group] not in (["if"], ["if", "else"])
            or len({(h[5], h[7:9]) for h in group}) != 1 or [h[6] for h in group] != list(range(len(group)))):
        return
    if not yes and len(group) == 1:
        if span[0] < group[0][8]:
            return
    else:
        h = group[int(not yes)]
        if not h[0] <= span[0] < span[1] <= h[1]:
            return
    return use[-1] + (" is true" if yes else " is false"), group[0][5], len(group)


def routes(b, edit, starts):
    h = b.d.hir
    a, z = edit[10:12]
    legs = [v for v in h["leg"] if v[4] == b.owner and a <= v[7] < v[8] <= z]
    jumps = [v for v in h["jump"] if v[4] == b.owner and a <= v[0] < v[1] <= z]
    outer = [v for v in legs if v[7:9] == (a, z)]
    loop = only(v for v in h["cycle"] if v[4] == b.owner and v[:2] == (a, z))
    label = None
    if loop:
        if len(jumps) != len(starts) or any(v[6:] != (loop[5], "break") for v in jumps):
            return
    elif edit[10:14] in h["block"] and edit[10:14] in h["label"] and len(jumps) == 1:
        label = b.d.source[a:z].split(b":")[0].strip()
        if not label.startswith(b"'") or jumps[0][-1] != "break":
            return
    elif jumps or len(outer) != 2 or len(legs) == 2:
        return
    seen, by_site = set(), {}
    for i in starts:
        x, y = span = tuple(b.site(i)["span"])
        if not a < x < y < z or span in by_site or b.site(i)["macros"] or list(span) != b.site(i)["callsite"]:
            return
        jump = only(v for v in jumps if v[0] < x < y == v[1])
        if jump:
            if (jump[:4] not in h["break"]
                    or b.d.source[jump[0]:x].split() != ([b"break", label] if label else [b"break"])):
                return
            jumps.remove(jump)
        elif loop or not only(t for t in h["tail"] if t[:2] == span):
            return
        tests = []
        for kind, yes, split, *_ in outcomes(b, b.events[i]["at"][0]):
            if kind != "bool":
                return
            test = condition(b, split, yes, span, legs)
            if not test:
                return
            tests.append(test)
            seen.add(test[1])
        if not tests or len({t[1] for t in tests}) != len(tests):
            return
        cues = {"When " + " and ".join(t[0] for t in tests) + ", "}
        if len(tests) == 1 and tests[0][2] == 2 and tests[0][0].endswith(" is false"):
            cues.add("In the else branch, ")
        by_site[span] = i, cues
    if not jumps and seen == {v[5] for v in legs}:
        return [by_site[s] for s in sorted(by_site)]


def at(b, i, t, cue, exp, brief):
    hit = t.match(exp, brief, context=lambda m, seq, j, w: seq[j][0] == cue
                  and all(not q[0] for q in seq[j+1:j+w]) and check_path(b, i, m, cue))
    if hit:
        return hit


def fresh(b, i, t, name, cue):
    c = call(b, i)
    if not ordinary(b, c) or c.result != i or c.args:
        return
    fn = c.target()
    if (fn, c.block["callee"], c.written[-2:]) not in (
            ("String::from", "std::convert::From::from", (1, "call")),
            ("String::new", "std::string::String::new", (0, "call"))):
        return
    if c.written[-2] and (not c.argument(0) or list(c.argument(0)[:2]) != c.block["arguments"][0]["span"]):
        return
    receipt = at(b, i, t, cue, quote(f"{name} receives the result of {fn}."),
                 quote(f"store the result of {fn} in {name}."))
    for u in b.lines[c.written[2]]:
        m = u.m
        if (not receipt or not dot(b, i, m) or m.lane or m.binding != t.m.binding
                or m.handle != t.m.handle or m.symbols != t.m.symbols or m.column != name):
            continue
        offer = at(b, i, u, cue, quote(f"the String from {fn} goes into {name}."),
                   quote(f"{fn} supplies the String for {name}."))
        if offer:
            yield [i], [offer, receipt]


def moved(b, i, t, name, cue):
    n = using(b, i)
    if n is None:
        return
    r = b.events[n]
    p = r["place"]
    l = p["local"]
    if (not noncopy(r) or p["projection"] or r["fields"] or b.v[l]["copy_type"]
            or r["type"] != b.events[i]["type"] or b.v[l]["ty"] != r["type"] or not r["repr"]["glue"]
            or b.site(n) != b.site(i) or not resolved_use(b, l, b.site(n)["span"], True) or b.events[i]["successor"]):
        return
    for s, src in dots(b, n):
        m = s.m
        if (not dot(b, n, m) or m.binding == t.m.binding or m.symbols[0].partition("@")[0] != src
                or m.column != src or tuple(b.site(n)["span"]) not in b.d.tokens[m.handle]
                or not check_path(b, n, m, cue)):
            continue
        loss = s.match([quote(f"{src}’s resource has moved."), quote(f"You can’t use {src}.")],
                       [quote(f"{src} moved."), quote("Unusable.")])
        offer = s.match("[Tt]" + quote(f"his provides the value moved from {src} for {name}."),
                        "[Tt]" + quote(f"he value moved from {src} supplies {name}."))
        if (not continues(s, loss, cue) or not continues(s, offer, cue)
                or any(seq[j+1][0] for seq, (j, _) in zip(s.words, loss[1:], strict=True))):
            continue
        receipt = at(b, n, t, cue, quote(f"{name} receives the value moved from {src}."),
                     quote(f"store the value moved from {src} in {name}."))
        if receipt:
            yield [i, n], [loss, offer, receipt]


def joined_values(b):
    for put in b.kind["Assignment"]:
        w = b.events[put]
        k = w["place"]["local"]
        if (w["op"] != "Use" or w["type"] != "std::string::String" or w["place"]["projection"]
                or w["fields"] or w["unsize_slice"] or w["successor"] or not w["repr"]["glue"]
                or b.v[k]["copy_type"] or not b.root(k) or b.v[k]["ty"] != w["type"]
                or b.reasons[put] or b.rows[put]["rule"] or b.site(put)["macros"]):
            continue
        j = using(b, put)
        if j is None or not noncopy(b.events[j]) or b.site(j) != b.site(put):
            continue
        p = b.events[j]["place"]
        l = p["local"]
        edit = written(b, put)
        starts = b.defs[l]
        if (not b.scratch(l) or p["projection"] or b.events[j]["fields"] or b.events[j]["type"] != w["type"]
                or b.v[l]["ty"] != w["type"] or b.v[l]["copy_type"] or not edit or edit[-1] != "assign" or len(starts) < 2
                or b.site(put)["span"] != b.site(put)["callsite"] or b.v[l]["source"]["macros"]
                or edit[6:8] != tuple(b.site(put)["span"]) or edit[10:12] != tuple(b.v[l]["source"]["span"])
                or only(q for q in b.users[l] if b.events[q]["k"] in READS | LEND) != j
                or not alternatives(b, l, j, starts)
                or any(b.events[i]["place"] != p or b.events[i]["type"] != w["type"]
                       or b.events[i]["fields"] or b.events[i]["unsize_slice"] or b.site(i)["lowering"]
                       or b.events[i]["repr"] != w["repr"] or b.events[i]["k"] not in ("Assignment", "CallResult")
                       for i in starts)):
            continue
        path = routes(b, edit, starts)
        drops = only({tuple(edge(b, i, put) or ()) for i in starts})
        if not path or not drops:
            continue
        for t, name in dots(b, put):
            m = t.m
            if not dot(b, put, m) or m.lane or not token(b, k, edit, m):
                continue
            claim, hits = [j, put], []
            for i, cues in path:
                read = fresh if b.events[i]["k"] == "CallResult" else moved
                group = only(q for cue in cues for q in read(b, i, t, name, cue))
                if not group:
                    break
                ids, refs = group
                claim.extend(ids)
                hits.extend(refs)
            else:
                if (all(hits.count(h) == 1 for h in hits)
                        and not any(b.reasons[n] or b.rows[n]["rule"] for n in claim)):
                    b.record(claim, hits, "assignment after conditional exits or nested tests", via=drops)
                    break
