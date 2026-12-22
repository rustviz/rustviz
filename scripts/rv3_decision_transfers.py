"""Check student moves in assertion messages and before explicit breaks.

Work backwards from a call argument or a StorageDead to the actual
operand. A second printed move is not a second source occurrence.
"""
from rv3_guard_transfers import dots, judge, real
from rv3_inventory import loc
from rv3_jump_ends import branch, departures, visible_exit
from rv3_link_exits import previous_break
from rv3_observe import Body, only, pointer_targets
from rv3_panic_paths import reporter
from rv3_paths import direct_outcome, outcomes, written_row, check_path
from rv3_transfers import noncopy, using


def assertion(b, split):
    bb = b.blocks[split]
    if not real(b, split) or not bb.get("switch") or len(bb["targets"]) != 2:
        return
    site = b.sites[loc(bb["end"])]
    expansion = site["macros"]
    if not expansion or expansion[-1][1] not in ("assert_eq", "assert_ne"):
        return
    name = expansion[-1][1]
    place = bb.get("tested")
    if not place or place["projection"] or b.v[place["local"]]["ty"] != "bool":
        return
    prod = only(b.defs[place["local"]])
    if prod is None:
        return
    value = b.events[prod]
    point = b.site(prod)
    if (value["place"] != place or point["macros"] != expansion
            or point["callsite"] != site["callsite"]):
        return
    if value["k"] == "Assignment":
        if (value["op"] != "Operator" or value["operator"] != "Eq"
                or value["at"] != [split, bb["end"][1]-1]):
            return
    elif value["k"] == "CallResult":
        prev = only(b.pred[split, 0])
        if (not prev or prev != tuple(value["at"]) or not real(b, prev[0])
                or b.blocks[prev[0]].get("callee") != "std::cmp::PartialEq::eq"
                or bb["end"][1] != 0):
            return
    else:
        return
    results = {}
    for t, j in bb["targets"]:
        case = direct_outcome(b, split, t)
        if j or not case or case[0] != "bool" or case not in outcomes(b, t):
            return
        results[case[1]] = t
    if set(results) != {True, False}:
        return
    # The expansion's own reporter must be the unique real successor
    # of the message, however many calls are needed to construct it.
    fail = name == "assert_ne"
    k = results[fail]
    seen = set()
    while k not in seen and real(b, k):
        seen.add(k)
        block = b.blocks[k]
        if reporter(b.raw, block) == tuple(site["callsite"]):
            if (block.get("failure_macro") == name+"_macro" and len(seen) > 1
                    and results[not fail] not in seen):
                return name, prod, results, tuple(site["callsite"])
            return
        if block.get("switch"):
            return
        nexts = [to for to, j in block["targets"] if not j and not b.blocks[to]["cleanup"]]
        if len(nexts) != 1:
            return
        k, = nexts


def drop(b, block):
    call = b.blocks[block]
    if not real(b, block) or call.get("callee") != "std::mem::drop":
        return
    arg = only(b.peers(call["end"], "Move"))
    if arg is None or not noncopy(b.events[arg]) or b.events[arg].get("ordinal") != 1:
        return
    slot = b.events[arg]["place"]
    if slot["projection"] or not b.scratch(slot["local"]):
        return
    w = only(b.defs[slot["local"]])
    if w is None or b.events[w]["at"] != [block, call["end"][1]-1] or not b.reaches(w, arg):
        return
    read = using(b, w)
    if read is None or not noncopy(b.events[read]) or b.site(read)["macros"]:
        return
    src = b.events[read]["place"]
    if not src["projection"] and b.root(src["local"]):
        return src["local"], read, w, arg


def compare_releases(b, split, result):
    from rv3_guard_transfers import ends, releases
    from rv3_contact import column

    name, prod, sides, call = result
    test = b.blocks[split]
    point = b.sites[loc(test["end"])]
    for i in b.kind["Borrow"]:
        issue = b.events[i]
        l = issue["place"]["local"]
        if (issue["kind"] != "Shared" or issue["loan"] is None or issue["place"]["projection"]
                or not b.root(l) or not b.v[l]["user"] or b.site(i)["macros"] != point["macros"]):
            continue
        passed = name == "assert_eq"
        end = only(k for k, e in releases(b, i) if e["at"] == test["end"]
                   and e["successor"] == [sides[passed], 0])
        if end is None or written_row(b, i) != written_row(b, end):
            continue
        row = written_row(b, end)
        lead = f"If {name}! finds " + ("equal" if passed else "unequal") + " values, "
        carriers = [t for t in b.participants[l] if t.m.line == t.m.end == row
                    and t.m.role in ("dot", "call") and t.m.endpoints == (t.m.handle, None)
                    and not t.m.lane and column(b, l, t.m) == b.root(l)]
        for style in range(2):
            release = ends(b.root(l), style)
            ok = (only(t for t in carriers if t.m.role == "dot")
                  and all(t.words[style].count((lead, release)) == 1 for t in carriers))
            judge(b, l, style, "assertion comparison release",
                  [prod, split, i, end, row, lead, sides[passed]], ok)


def compare(b):
    for split in range(len(b.blocks)):
        result = assertion(b, split)
        if not result:
            continue
        name, prod, sides, (a, z) = result
        paths = {eq: drop(b, k) for eq, k in sides.items()}
        if not all(paths.values()) or paths[True][0] != paths[False][0]:
            continue
        compare_releases(b, split, result)
        for eq, (l, read, w, arg) in paths.items():
            start, end = b.site(read)["span"]
            if not (a <= start < end <= z if eq == (name == "assert_ne") else z <= start):
                continue
            label = f"If {name}! finds " + ("equal" if eq else "unequal") + " values, "
            x = b.root(l)
            row = written_row(b, read)
            if eq == (name == "assert_ne"):
                lane = only(k for (owner, k), arm in b.d.legs.items() if owner == b.owner
                            and arm[-1] == "if" and arm[:2] == arm[4:6] == arm[8:10] == (a, z))
            else:
                lane = ""
            for style in range(2):
                text = x + (" moved into drop." if style else "’s resource has moved into drop.")
                source = only(t for t in dots(b, l) if t.m.line == row and t.m.lane == lane
                              and t.words[style][0] == (label, text))
                arrow = only(t for t in b.overlays[0, l] if t.m.line == t.m.end == row
                             and not t.m.lane and t.m.role == "arrow" and not t.m.endpoints[1]
                             and t.words[style] == [(label, "move from " + x + " to drop.")])
                judge(b, l, style, "assertion comparison and move",
                      [prod, split, eq, read, w, arg, row, label], source and arrow)


def written(b, n, binding):
    a, z = b.site(n)["span"]
    if (not binding or binding.body != b.body or b.site(n)["macros"]
            or [a, z] != b.site(n)["callsite"]):
        return False
    return any(x[:2] == (a, z) and x[4:7] == (b.owner, binding.start, binding.stop)
               and x[-1] == binding.name for x in b.d.hir["use"])


def earlier(b, n, q):
    actual = previous_break(b, n)
    if not actual or actual[1] != q:
        return
    jump = actual[0]
    dest = b.events[n]["place"]
    prev = only(b.pred[tuple(b.events[n]["at"])])
    if not prev or prev[0] != b.events[jump]["at"][0]:
        return
    action = only(b.peers(prev, "DropSite", dest))
    if action is None:
        return
    end = b.events[action]
    if (end["drop_live"] or dest not in end["absent"] or not end["tracked"] or
            end["normal"] != b.events[n]["at"] or not end["arrivals"] or
            not all(x["absent"] and not x["any"] for x in end["arrivals"])):
        return
    before = only(b.pred[prev[0], 0])
    if not before or not real(b, before[0]) or before[1] != 1:
        return
    assign = only(b.peers([before[0], 0], "Assignment"))
    if assign is None or not b.reaches(assign, jump):
        return
    target = b.events[assign]["place"]
    arg = using(b, assign)
    if (arg is None or target["projection"] or not noncopy(b.events[arg])
            or not b.root(target["local"])):
        return
    slot = b.events[arg]["place"]
    if slot["projection"] or not b.scratch(slot["local"]):
        return
    stage = only(b.defs[slot["local"]])
    if stage is None or not b.reaches(stage, arg):
        return
    read = using(b, stage)
    row = written_row(b, assign)
    if (read is None or not noncopy(b.events[read]) or b.events[read]["place"] != dest
            or not row or row >= q[2] or written_row(b, read) != row):
        return
    return read, stage, arg, assign, action, jump, row, target["local"]


def replacement_exit(b, n, jump, proof, style):
    """A move can also overwrite an initialized destination. The old
    value is dropped on the assignment row. Check the full transfer
    there and require a *scope-only* exit for the now-absent source.
    An extra move at the break cannot satisfy this reading.
    """
    read, _, _, assign, _, _, row, to = proof
    source = b.events[n]["place"]["local"]
    x, y = b.root(source), b.root(to)
    dest = b.events[assign]
    drop = only(i for i in b.kind["DropSite"] if b.events[i]["place"] == dest["place"]
                and b.events[i]["normal"] == dest["at"])
    if drop is None:
        return False
    old = b.events[drop]
    if (not old["replace"] or not old["drop_live"] or not old["arrivals"]
            or not all(a["whole"] and not a["absent"] for a in old["arrivals"])
            or not b.reaches(read, drop) or written_row(b, drop) != row
            or dest["type"] != b.events[read]["type"] or dest["type"] != "std::string::String"):
        return False
    ends = [t for t in dots(b, source) if t.m.line == jump[2] and visible_exit(b, n, jump, t.m)]
    if len(ends) != 1 or len(ends[0].words[style]) != 1:
        return False
    lead, message = ends[0].words[style][0]
    scope = x + (" leaves scope." if style else " goes out of scope.")
    if not lead or message != scope or not branch(b, n, jump, ends[0].m, lead):
        return False
    moved = (f"{x} moved. Unusable." if style else
             f"{x}’s resource has moved. You can’t use {x}.")
    # All three statements depend on this branch. Compare each
    # heading with the one independently proven at the break.
    loss = (f"old value in {y} dropped." if style else
            f"Rust drops the old value in {y} before replacing it.")
    receipt = (f"store the value moved from {x} in {y}." if style else
               f"{y} receives the value moved from {x}.")
    owner = f"{y} " + ("" if style else "now ") + f"owns the replacement String (requires mut on {y})."
    transfer = (" " + lead).join((loss, receipt, owner))
    left = only(t for t in dots(b, source) if t.m.line == row and written(b, read, t.m.binding)
                and t.m.words[style] == lead + moved and check_path(b, read, t.m, lead))
    right = only(t for t in dots(b, to) if t.m.line == row and written(b, assign, t.m.binding)
                 and t.m.words[style] == lead + transfer and check_path(b, assign, t.m, lead)
                 and check_path(b, drop, t.m, lead))
    if not left or not right:
        return False
    from rv3_departures import routes
    path = routes(b.d, b.raw)
    marks = [(left.m, read), (right.m, assign)]
    return bool(ends[0].m.lane and all(
        m.lane.split("/")[-1] == ends[0].m.lane.split("/")[-1]
        and path.lane(m, tuple(b.site(i)["span"])) for m, i in marks
    ))


def leave(b):
    for n, jump in departures(b):
        if jump[-1] != "break" or not (proof := earlier(b, n, jump)):
            continue
        read, _, _, assign, _, _, row, to = proof
        l = b.events[n]["place"]["local"]
        x, y = b.root(l), b.root(to)
        if not x or not y:
            continue
        for style in range(2):
            claim = f"{x} already moved to {y} on L{row}."
            scope = x + (" leaves scope." if style else " goes out of scope.")
            done = only((t, lead) for t in dots(b, l) if t.m.line == jump[2]
                        and visible_exit(b, n, jump, t.m) for lead, s in t.words[style]
                        if s == claim and t.words[style] == [(lead, claim), (lead, scope)]
                        and lead and branch(b, n, jump, t.m, lead))
            ok = False
            if done:
                _, lead = done
                sent = x + (" moved." if style else "’s resource has moved.")
                receipt = (f"store the value moved from {x} in {y}." if style else
                           f"{y} receives the value moved from {x}.")
                left = only(t for t in dots(b, l) if t.m.line == row and written(b, read, t.m.binding)
                            and (lead, sent) in t.words[style] and check_path(b, read, t.m, lead))
                right = only(t for t in dots(b, to) if t.m.line == row and written(b, assign, t.m.binding)
                             and (lead, receipt) in t.words[style] and check_path(b, assign, t.m, lead))
                ok = left and right
            elif replacement_exit(b, n, jump, proof, style):
                b.d.stats["verified move before replacement and scope-only break"] += 1
                ok = True
            judge(b, l, style, "earlier move at written break", list(proof), ok)


def inspect(d):
    tests = any(z.get("failure_macro") in ("assert_eq_macro", "assert_ne_macro")
                for raw in d.bodies.values() for z in raw["blocks"])
    if not tests and not d.hir["jump"]:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d, raw, targets)
        if tests:
            compare(b)
        if d.hir["jump"]:
            leave(b)
