"""A single lexical end shown for both outcomes of a test.

Read two *different* compiler occurrences on the same column. Recover the
switch by walking backwards, then try to bypass the end on each normal
continuation. An owner's two drop sites must also have independent,
unconditional witnesses in the elaborated drop graph.
"""
import re
from rv3_calls import call
from rv3_contact import column
from rv3_destruction import single_runtime
from rv3_link_exits import endpoint
from rv3_observe import Body, only, pointer_targets, quote
from rv3_paths import check_path, direct_outcome, outcomes, written_row


ENDING = " goes out of scope on both paths."
PASS = re.compile(r"On each pass where [\w.]+\([\w.]*\) is (?:true|false), ")


def forced(b, start, stop):
    """Every normal continuation reaches stop. Exclude even a possible cycle."""
    pending = [(start, False)]
    seen = {}
    while pending:
        k, finish = pending.pop()
        if finish:
            seen[k] = True
            continue
        block = b.blocks[k]
        if block["cleanup"] or not block["real"] or seen.get(k) is False:
            return False
        if k == stop or seen.get(k):
            continue
        seen[k] = False
        pending.append((k, True))
        edges = [(t, j) for t, j in block["targets"] if not b.blocks[t]["cleanup"]]
        if not edges or any(j or t in block.get("invalid", ()) for t, j in edges):
            return False
        pending.extend((t, False) for t, _ in edges)
    return True


def both(b, ends):
    legs = [outcomes(b, b.events[n]["at"][0]) for n in ends]
    cut = only((x, y) for x in legs[0] for y in legs[1]
               if x[0] == y[0] and x[0] in ("variant", "bool") and x[1] != y[1]
               and x[2] == y[2] and x[3] != y[3])
    if not cut:
        return
    split = cut[0][2]
    bb = b.blocks[split]
    if (len(bb["targets"]) != 2 or sorted(bb["targets"]) != sorted([[x[3], 0] for x in cut])
            or not all(forced(b, x[3], b.events[n]["at"][0]) for x, n in zip(cut, ends, strict=True))):
        return
    return split


def evidence(b, m):
    key = m.binding
    if (not key or key.body != b.body or m.role not in ("dot", "call") or m.lane
            or m.endpoints != (m.handle, None) or m.line != m.end
            or key != b.d.chosen.get(m.handle) or (key.start, key.stop) not in b.d.tokens[m.handle]):
        return
    l = key.local
    # A call can expose the adjacent dot's text in the viewer. Require
    # the original dot as well. Only that dot supplies a ledger receipt.
    if m.role == "call" and not only(x for x in b.participants[l] if x.m.role == "dot"
                                    and x.m.binding == key and x.m.endpoints == m.endpoints
                                    and x.m.line == m.line == x.m.end and x.m.lane == m.lane
                                    and x.m.words == m.words):
        return
    name = column(b, l, m)
    if not name or b.root(l) != key.name:
        return
    ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
    if (len(ends) != 2 or b.site(ends[0])["span"] != b.site(ends[1])["span"]
            or any(not endpoint(b, n) or written_row(b, n) != m.line for n in ends)):
        return
    split = both(b, ends)
    writes = b.defs[l]
    if (split is None or not writes or not b.v[l].get("pattern")
            or not all(b.events[i]["k"] == "Assignment" and not b.events[i]["place"]["projection"]
                       and forced(b, b.events[i]["at"][0], split) for i in writes)):
        return
    # No incoming path may reach the switch without establishing the
    # binding. In an or-pattern, either definition can be the last one.
    remaining = [split]
    seen = set()
    while remaining:
        k = remaining.pop()
        if k in seen or any(b.events[i]["at"][0] == k for i in writes):
            continue
        seen.add(k)
        if not k or not b.pred.get((k, 0)):
            return
        remaining.extend(j for j, _ in b.pred[k, 0])
    sites = [n for n in b.users[l] if b.events[n]["k"] == "DropSite" and
             not b.blocks[b.events[n]["at"][0]]["cleanup"]]
    ids = list(ends)
    if b.v[l]["needs_drop"]:
        if len(sites) != 2:
            return
        for n in ends:
            event = b.events[n]
            site = only(i for i in sites if b.events[i]["place"] == event["place"]
                        and b.events[i]["normal"] == event["at"] and b.site(i)["span"] == b.site(n)["span"])
            if site is None or b.rows[site]["rule"]:
                return
            run = single_runtime(b, site)
            if run is None or b.rows[run]["rule"]:
                return
            ids.extend([site, run])
    elif sites:
        return
    return ids, writes, name


def receipt(b, t, problems=None):
    info = evidence(b, t.m)
    if not info:
        return
    ids, via, name = info
    full = [quote(name + ENDING)]
    short = full.copy()
    if len(ids) > 2:
        # Both forms denote the same proved whole drop. Require one
        # matched pair, never a resource claim on only one style.
        value = any(body in ("Its value is dropped.", "Value dropped.")
                    for seq in t.words for _, body in seq)
        full.append(quote("Its value is dropped." if value else "Its resource is dropped."))
        short.append(quote("Value dropped." if value else "Resource dropped."))

    def unqualified(m, seq, start, width):
        return (not any(cue for cue, _ in seq[start:start+width])
                and sum(ENDING in body for _, body in seq) == 1
                and (width > 1 or start+1 == len(seq) or seq[start+1][1] not in
                     ("Resource dropped.", "Its resource is dropped.", "Its value is dropped.", "Value dropped.")))

    hit = t.match(full, short, context=unqualified)
    if hit:
        return ids, via, hit
    if problems is not None:
        for mode, expected in enumerate((full, short)):
            seq = t.words[mode]
            if not any(unqualified(t.m, seq, i, len(expected))
                       and all(re.fullmatch(rx, seq[i+j][1]) for j, rx in enumerate(expected))
                       for i in range(len(seq)+1-len(expected))):
                problems.append(mode)


def repeated_exits(b):
    for t in (item for group in b.participants.values() for item in group):
        if t.m.role != "dot" or ENDING not in t.m.words[0]:
            continue
        entry = receipt(b, t)
        if entry:
            ids, via, hit = entry
            b.record(ids, [hit], "scope end on both outcomes after binding", via=via)


def loop_exits(b, t):
    """Check a repeated scope ending selected by the value of a loop
    call. SwitchInt may switch directly on a call even under unary !."""
    m = t.m
    l = m.binding.local
    name = column(b, l, m)
    ends = [i for i in b.users[l] if b.events[i]["k"] == "ScopeEnd"]
    if (not name or m.lane or m.role != "dot" or m.endpoints != (m.handle, None)
            or len(ends) != 2 or not b.v[l]["needs_drop"]
            or any(not endpoint(b, i) or written_row(b, i) != m.line for i in ends)):
        return
    k = both(b, ends)
    if k is None:
        return
    sw = b.blocks[k]
    tested = sw["tested"]
    writer = only(b.defs[tested["local"]])
    if writer is None or tested["projection"]:
        return
    result = b.events[writer]
    actual = call(b, writer) if result["k"] == "CallResult" else None
    if (not actual or not actual.written or actual.target() != actual.function
            or result["type"] != "bool" or result["place"] != tested or result["successor"] != sw["end"]
            or actual.written[:2] != tuple(b.site(writer)["span"]) or b.site(writer)["macros"]):
        return
    expected = [[], []]
    for i in ends:
        end = b.events[i]
        n = only(j for j in b.users[l] if b.events[j]["k"] == "DropSite"
                 and b.events[j]["normal"] == end["at"] and b.events[j]["place"] == end["place"])
        if n is None:
            return
        site = b.events[n]
        branch = direct_outcome(b, k, site["at"][0])
        if not branch or branch[0] != "bool" or b.site(n)["span"] != b.site(i)["span"]:
            return
        cue = f"On each pass where {b.source(writer)} is {str(branch[1]).lower()}, "
        if not check_path(b, i, m, cue):
            return
        dropped = single_runtime(b, n) is not None
        if not dropped and (end["place"] not in site["absent"] or end["place"] in site["initialized"]
                            or site["drop_live"] or site["replace"] or not site["tracked"]
                            or next(iter(b.peers(site["at"], "RuntimeDrop")), None) is not None):
            return
        for style, words in enumerate(expected):
            finish = "leaves scope." if style and not dropped else "goes out of scope."
            words.append((cue, name + " " + finish))
            if dropped:
                words.append(("", "Resource dropped." if style else "Its resource is dropped."))
    return expected


def after_question(b, t):
    """Verify the two outcomes *after* one ?, keeping its third end separate.

    Truth screen only. Do not give the unconditional two-endpoint rule a
    third occurrence, or use this reading to close a missing event.
    """
    from rv3_question_paths import branches
    from rv3_departures import routes
    m = t.m
    key = m.binding
    if (not key or key.body != b.body or m.role != "dot" or m.lane or m.line != m.end
            or m.endpoints != (m.handle, None) or key != b.d.chosen.get(m.handle)
            or (key.start, key.stop) not in b.d.tokens[m.handle]):
        return
    l = key.local
    name = column(b, l, m)
    if not name or b.root(l) != key.name or not b.v[l].get("pattern"):
        return
    ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
    if (len(ends) != 3 or not all(endpoint(b, n) for n in ends)
            or any(b.site(n)["span"] != b.site(ends[0])["span"] for n in ends)):
        return
    # Recover the desugaring using HIR, Try::branch and its typed
    # discriminant, independent of the displayed order of the clauses.
    arms = list(branches(b))
    yes = only(a for a in arms if a.success)
    no = only(a for a in arms if not a.success)
    if (not yes or not no or yes.call != no.call or yes.split != no.split
            or yes.span != no.span or yes.leg == no.leg
            or only(q[:2] for q in b.d.hir["question"] if q[4] == b.owner) != yes.span):
        return
    def on(n, branch):
        return any((k, leg) == (branch.split, branch.leg)
                   for _, _, k, leg, _ in outcomes(b, b.events[n]["at"][0]))
    failure = only(n for n in ends if on(n, no))
    normal = [n for n in ends if on(n, yes)]
    if (failure is None or len(normal) != 2 or failure in normal
            or any(written_row(b, n) != m.line for n in normal)):
        return
    source = only(routes(b.d, b.raw).origins(b.events[failure]["at"]))
    split = both(b, normal)
    if (not source or not source.residual or source.span != no.span
            or split is None or not forced(b, yes.leg, split)
            or not forced(b, no.leg, source.write[0])
            or not forced(b, source.write[0], b.events[failure]["at"][0])):
        return
    # The same pattern write must establish the displayed binding before
    # the question. Subsequent end sites are local to the selected arms.
    write = only(i for i in b.defs[l] if b.site(i)["span"] == b.v[l]["source"]["span"])
    if (write is None or b.events[write]["k"] != "Assignment" or b.events[write]["place"]["projection"]
            or not forced(b, b.events[write]["at"][0], yes.split)):
        return
    drops = [n for n in b.users[l] if b.events[n]["k"] == "DropSite" and not b.events[n]["replace"]
             and not b.blocks[b.events[n]["at"][0]]["cleanup"]]
    resource = b.v[l]["needs_drop"]
    if resource:
        if len(drops) != 3:
            return
        for n in ends:
            end = b.events[n]
            site = only(i for i in drops if b.events[i]["place"] == end["place"]
                        and b.events[i]["normal"] == end["at"] and b.site(i)["span"] == b.site(n)["span"])
            if site is None or single_runtime(b, site) is None:
                return
    elif drops:
        return
    for seq, effect in zip(t.words, ("Its resource is dropped.", "Resource dropped."), strict=True):
        index = only(i for i, (_, body) in enumerate(seq) if body.endswith(ENDING))
        if index is None or seq[index] != ("When ? succeeds, ", name + ENDING):
            return
        tail = seq[index+1:]
        if tail != ([("", effect)] if resource else []):
            return
    return normal


def inspect(d):
    slots = [i for i, m in enumerate(d.marks)
             if any(ENDING in text or ("On each pass where " in text and text.count("scope") >= 2
                                       and PASS.search(text)) for text in m.words)]
    if not slots:
        return
    targets = {t.target: t for t in pointer_targets(d)}
    bodies = {}
    for slot in slots:
        t = targets.get(slot)
        if not t or not t.m.binding or t.m.binding.body not in d.bodies:
            d.flag(d.marks[slot], "unattached paired scope end", "no visible binding", 0)
            continue
        owner = t.m.binding.body
        if owner not in bodies:
            bodies[owner] = Body(d, d.bodies[owner], list(targets.values()))
        b = bodies[owner]
        if any(ENDING in text for text in t.m.words):
            failed = []
            if after_question(b, t):
                d.stats["paired scope ends after ?"] += 1
            elif receipt(b, t, failed):
                d.stats["paired scope ends"] += 1
            else:
                for j in failed or [0, 1]:
                    d.flag(t.m, "paired scope end", "missing common outcome or different binding", j)
        else:
            expected = loop_exits(b, t)
            for mode, seq in enumerate(t.words):
                if not expected or seq != expected[mode]:
                    d.flag(t.m, "loop scope outcome", expected, mode)
                else:
                    d.stats["loop call and scope end"] += 1
