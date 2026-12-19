"""A field leaves a product owned through a Box.

Resolve the dereference and the field index through the actual product
passed to Box::new. Require the root state, the field dot and the same
transfer on the arrow. Pattern assignments have a separate source use.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import anchors, column, on_site
from rv3_link_box_contents import delivered
from rv3_link_branch_products import condition, record
from rv3_link_initializers import receipt
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot, say
from rv3_observe import READS, only, quote
from rv3_paths import outcomes, written_row
from rv3_receipts import inputs
from rv3_transfers import arrow_phrase, noncopy, using


def origin(b, i):
    w = b.events[i]
    n = using(b, i)
    if n is None:
        return
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    steps = p["projection"]
    field = only(e["fields"])
    if (not noncopy(e) or not field or len(steps) != 2 or steps[0] != "deref"
            or not isinstance(steps[1], dict) or set(steps[1]) != {"field"}
            or not b.root(l) or v["ref"] or v["copy_type"] or not v["needs_drop"] or v["guard_ref"]
            or not v["ty"].startswith("std::boxed::Box<") or b.site(n) != b.site(i)
            or b.site(n)["lowering"] or b.site(n)["macros"] or b.site(n)["span"] != b.site(n)["callsite"]
            or w["place"]["projection"] or w["fields"] or w["successor"] is not None
            or w["unsize_slice"] or w["type"] != e["type"] or w["repr"] != e["repr"]
            or only(k for k in b.users[l] if b.events[k]["k"] == "Move"
                    and written_row(b, k) == written_row(b, n)) != n):
        return
    k = w["place"]["local"]
    if (l == k or not k or b.v[k]["ty"] != e["type"] or b.v[k]["copy_type"]
            or b.v[k]["needs_drop"] != e["repr"]["glue"] or b.v[k]["ref"]):
        return
    d = only(u for u in b.defs[l] if not b.events[u]["place"]["projection"] and b.reaches(u, n))
    if d is None or b.events[d]["k"] != "CallResult":
        return
    if not path_to(b, d, n) and not only(case for case in outcomes(b, e["at"][0])
                                         if case[0] == "bool" and path_to(b, d, n, case)):
        return
    c = call(b, d)
    if (not c or not ordinary(b, c) or c.result != d or c.block["callee"] != "std::boxed::Box::<T>::new"
            or c.target() != "Box::new" or set(c.args) != {1} or b.events[d]["type"] != v["ty"]
            or b.events[d]["callee"] != c.block["callee"] or not b.events[d]["successor"]):
        return
    j = c.args[1]
    r = b.events[j]
    a = b.definition(j)
    if (a is None or not noncopy(r) or r["place"]["projection"] or r["fields"]
            or sole(b, a, READS) != j or not b.reaches(a, j) or not path_to(b, a, j)
            or c.block["arguments"] != [b.site(a)] or b.site(j) != c.site):
        return
    u = b.events[a]
    q = u.get("aggregate")
    if (not q or q["kind"] not in ("struct", "tuple") or q.get("destructor")
            or u["place"] != r["place"] or u["type"] != r["type"] or u["repr"] != r["repr"]
            or v["ty"] != "std::boxed::Box<" + u["type"] + ">"):
        return
    pos = steps[1]["field"]
    fields = q["fields"] if q["kind"] == "struct" else [str(x) for x in range(q["arity"])]
    z = (inputs(b, a) or {}).get(pos)
    if (not 0 <= pos < len(fields) or fields[pos] != field or z is None
            or not noncopy(b.events[z]) or b.events[z]["type"] != e["type"]
            or b.events[z]["repr"] != e["repr"] or not member(b, a, z)):
        return
    return n, l, k, field, [f for f in fields if f != field], [d, j, a, z]


def syntax(b, i, n, k, key, field):
    site = tuple(b.site(n)["span"])
    span = site
    if b.root(k):
        pat = b.v[k].get("pattern")
        if not pat or pat["macros"] or pat["span"] != pat["callsite"]:
            return
        pos = tuple(pat["span"])
        init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                    and h[10:12] == pos and h[8] == h[9] == written_row(b, i))
        test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == pos
                    and h[2] == h[3] == written_row(b, i))
        leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[11:13] == pos and h[-1] == "match"
                   and h[6] == 0 and h[13] == h[14] == written_row(b, i))
        if sum(map(bool, (init, test, leg))) != 1:
            return
        if init:
            span = init[:2]
        elif test:
            span = test[10:12]
        elif (only(h for h in b.d.hir["leg"] if h[4:6] == leg[4:6]) == leg
              and only(h for h in b.d.hir["match"] if h == leg[7:11])):
            use = only(h for h in b.d.hir["use"] if h[4] == b.owner and leg[7] < h[0] < h[1] < pos[0])
            if (not use or b.d.source[leg[7]:use[0] - 1].strip() != b"match"
                    or b.d.source[use[1]:pos[0]].strip() != b"{"):
                return
            span = (use[0] - 1, use[1])
        else:
            return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and span[0] <= h[0] < h[1] <= span[1])
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
        return
    if span == site:
        access = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == span
                      and h[6:8] == use[:2] and str(h[-1]) == field)
        if access and site[0] == use[0] and b.d.source[use[1]:site[1]].decode() == "." + field:
            return use[:2], (use[1] + 1, site[1])
    elif (b.root(k) and pos[0] < site[0] < site[1] < pos[1]
          and span == (use[0] - 1, use[1]) and b.d.source[span[0]:use[0]] == b"*"
          and tuple(b.v[k]["source"]["span"]) == site):
        return use[:2], None


def strokes(b, n, l, key, use, mark, label, rest, cue):
    root = key.name
    ex = [f"{label} was moved out, so you can’t use {root} as a whole."]
    br = [f"{label} moved out."]
    if rest:
        other = " and ".join(root + "." + f for f in rest)
        ex.append(f"You can still read {other}.")
        br.append(f"{other} still usable.")
    else:
        br.append(f"No whole use of {root}.")
    found = [t for t in b.participants[l] if t.m.role in ("line", "branch_line")
             and t.m.line == mark.line and t.m.column == root and t.m.end > mark.line]
    if not found or len({(t.m.handle, t.m.lane, t.m.end) for t in found}) != 1:
        return
    # A branch can have several reachable parts ending at one join.
    # Moving a copy to another row must not quietly shrink the set.
    first = found[0].m
    handle = first.handle
    visible = {s.id: s for s, _ in b.d.strokes if s.hit and s.handle == handle
               and (s.line == mark.line and s.end > s.line
                    or s.lane == first.lane and s.end == first.end)}
    if {t.m.id for t in found} != visible.keys():
        return
    hits = []
    for t in found:
        m = t.m
        s = visible[m.id]
        if (not on_site(b, n, m) or m.lane != mark.lane or m.binding != key
                or m.end != s.end or m.lane != s.lane or column(b, l, m) != root
                or m.role != ("branch_line" if m.lane else "line") or m.handle == mark.handle
                or m.symbols != (mark.symbols[0].rpartition(".")[0], "")
                or m.endpoints != (m.handle, None) or m.words != [" ".join(ex), " ".join(br)]
                or not {use, (key.start, key.stop)} <= b.d.tokens.get(m.handle, set())
                or not condition(b, n, m, cue)):
            return
        hit = t.match(list(map(quote, ex)), list(map(quote, br)))
        if not hit:
            return
        hits.append(hit)
    return hits


def destinations(b, i, n, k, m, label):
    if not b.root(k):
        yield from delivered(b, i, n, k, m)
        return
    for t, goal in anchors(b, k):
        d = t.m
        key = d.binding
        if (d.handle != m.endpoints[1] or d.symbols != (m.symbols[1], "") or goal != key.name
                or d.symbols[0].partition("@")[0] != goal or not anchored(b, d) or not dot(b, i, d)
                or column(b, k, m, 1) != goal or not b.v[k]["user"]
                or not b.v[k]["source"]["span"][0] <= key.start < key.stop <= b.v[k]["source"]["span"][1]
                or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                            and h[:2] == (key.start, key.stop) and h[-1] == goal)):
            continue
        hit = receipt(b, i, n, t, label, goal, None, m.line)
        if hit:
            yield goal, [], [], (hit, agreement(t, hit))


def evidence(b, i, n, l, k, field, rest, via):
    label = b.root(l) + "." + field
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        if (not key or not dot(b, n, m) or key.local != l or key.name != b.root(l)
                or m.column != label or column(b, l, m, field=True) != label
                or not m.symbols[0].endswith("." + field)
                or m.symbols[0].rpartition(".")[0].partition("@")[0] != key.name):
            continue
        plan = syntax(b, i, n, k, key, field)
        if not plan:
            continue
        use, token = plan
        if token and token not in b.d.tokens.get(m.handle, ()):
            continue
        for a in b.overlays[0, l]:
            ar = a.m
            if (ar.role != "arrow" or ar.line != ar.end or ar.line != m.line or ar.lane
                    or ar.endpoints[0] != m.handle or ar.symbols[0] != m.symbols[0]
                    or column(b, l, ar, 0, field=True) != label or b.binding(ar, m.handle) != key):
                continue
            for goal, extra, support, dest in destinations(b, i, n, k, ar, label):
                words = arrow_phrase(b, n, label, goal)
                move = say(b, n, t, *words)
                cue = agreement(t, move)
                arrow = say(b, n, a, *words)
                if (cue is None or cue == "On this path, " or agreement(a, arrow) != cue
                        or dest and dest[1] != cue or not condition(b, i, ar, cue)
                        or not cue and (m.lane or not path_to(b, via[0], n))
                        or extra and not condition(b, extra[0], ar, cue)):
                    continue
                losses = strokes(b, n, l, key, use, m, label, rest, cue)
                if losses:
                    hits = [arrow, move, *losses]
                    if dest:
                        hits.append(dest[0])
                    yield hits, extra, [*via, *support]


def box_members(b):
    for i in b.kind["Assignment"]:
        data = origin(b, i)
        if data and (proof := only(evidence(b, i, *data))):
            hits, extra, via = proof
            record(b, [data[0], i, *extra], hits, "move of one field through a Box", via)
