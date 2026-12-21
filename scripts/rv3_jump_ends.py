"""Which written jump ends this binding?

Read the HIR destination, actual normal control flow and the student's
pointer targets. No renderer mark id, exit annotation or producer witness
can establish this correspondence.
"""
from collections import defaultdict
import re
from rv3_inventory import loc
from rv3_link_exits import previous_break
from rv3_link_jumps import destination
from rv3_observe import Body, only, pointer_targets
from rv3_paths import check_path, outcomes, written_row
from rv3_scope_exits import forced


def shared_ends(d):
    """Resolve a reused column at a loop exit from linked HIR
    declaration/use tokens and disjoint StorageDead extents."""
    from bisect import bisect_right
    if not d.hir["jump"]:
        return
    keys = defaultdict(set)
    for (handle,_), key in d.loop_declarations.items():
        keys[handle].add(key)
    for handle, declared in d.declared.items():
        keys[handle].update(declared)
    for handle, bindings in keys.items():
        if len(bindings) < 2:
            continue
        spans = {}
        linked = set()
        for key in bindings:
            token = (key.start, key.stop)
            origin = (key.body,*token)
            if d.by_definition.get(origin) != key or len(d.equivalent[origin]) != 1:
                break
            if token in d.tokens[handle] or any(
                    u[4:7] == origin and u[:2] in d.tokens[handle] for u in d.hir["use"]):
                linked.add(key)
            raw = d.bodies[key.body]
            end = only({tuple(s["span"]) for s in raw["sites"].values()
                        if s.get("ends_slot") == key.local and not s["macros"]})
            if not end or d.source[slice(*end)] != b"}" or end[0] < key.stop:
                break
            spans[key] = end
        else:
            for key,(x,y) in spans.items():
                if key not in linked or any(other != key and other.start < y and key.start < z
                       for other,(_,z) in spans.items()):
                    continue
                for a,z,lo,hi,owner,_,target,_ in d.hir["jump"]:
                    if (owner != key.body or not key.stop <= a < z <= x or lo != hi
                            or not any(q[4:6] == (owner,target) and q[0] <= key.start < y <= q[1]
                                       for q in d.hir["cycle"])):
                        continue
                    for line in (lo,bisect_right(d.offs,x)):
                        if (sum(k.line<=line<=bisect_right(d.offs,q[0]) for k,q in spans.items())==1
                                and d.loop_declarations.get((handle,line),key)==key):
                            d.loop_declarations[handle,line] = key


def clean(b, k):
    g = b.blocks[k]
    return (g["real"] and not g["cleanup"] and g.get("checked")
            and g["targets"] == g.get("checked_targets"))


def backedge(b, start, test, loop):
    """Follow only the epilogue. Return at the first dominating header."""
    k, pos = start
    visited = set()
    while k not in visited and clean(b, k):
        visited.add(k)
        g = b.blocks[k]
        if any(b.events[n]["k"] != "ScopeEnd" for q in range(pos, g["end"][1])
               for n in b.at.get(loc([k, q]), ())):
            return False
        if g.get("switch") or g.get("callee") or g.get("invalid"):
            return False
        to = only(t for t, j in g["targets"] if not j and not b.blocks[t]["cleanup"])
        if to is None or not b.blocks[to]["real"] or b.blocks[to]["cleanup"]:
            return False
        # The loop header itself may have a FalseUnwind. We stop at
        # its entry, before any of its real or imaginary successors.
        if (tuple(b.sites[loc([to, 0])]["callsite"]) == loop
                and len(b.pred.get((to, 0), ())) > 1):
            todo = [test]
            seen = set()
            while todo:
                node = todo.pop()
                if node == to or node in seen:
                    continue
                if not node or not b.pred[node, 0]:
                    return False
                seen.add(node)
                todo.extend(p for p, _ in b.pred[node, 0])
            return True
        k, pos = to, 0
    return False


def continues(b, n, jump, loop):
    """A continue often has no instruction. Require a distinct HIR arm
    ending at this jump and the corresponding edge back to this loop."""
    x, y = jump[:2]
    g = b.events[n]["at"]
    arms = [(key, arm) for (owner, key), arm in b.d.legs.items()
            if owner == b.owner and arm[-1] in ("if","else") and arm[0] <= x < y <= arm[1]]
    if not arms:
        return False
    key, arm = min(arms, key=lambda a: a[1][1] - a[1][0])
    if (any(arm[0] <= a < x < y <= z <= arm[1] and (a,z) != arm[:2]
            for a,z,*_ in b.d.hir["block"])
            or any(y <= a < z <= arm[1] for a,z,*_ in b.d.hir["stmt"])
            or [j for j in b.d.hir["jump"] if j[4] == b.owner and
                arm[0] <= j[0] < j[1] <= arm[1]] != [jump]):
        return False
    match = only(c for c in outcomes(b, g[0]) if c[0] == "bool"
                 and c[1] == key.endswith(".0") and clean(b,c[2])
                 and tuple(b.sites[loc(b.blocks[c[2]]["end"])]["span"]) == arm[8:10])
    if not match:
        from rv3_passes import lazy_exit
        match = lazy_exit(b, g[0], arm[8:10], key.endswith(".0"))
    return bool(match and forced(b, match[3], g[0]) and backedge(b, g, match[2], loop[:2]))


def jumps(b):
    return {q: loop for q in b.d.hir["jump"] for loop in b.d.hir["cycle"]
            if q[4] == b.owner and loop[4:6] == (q[4], q[6]) and q[:2] != loop[:2]
            and loop[0] <= q[0] < q[1] <= loop[1]}


def departures(b):
    written = jumps(b)
    if not written:
        return
    for n in b.kind["ScopeEnd"]:
        event = b.events[n]
        l = event["place"]["local"]
        v = b.v[l]
        site = b.site(n)
        if (not clean(b,event["at"][0]) or event["place"]["projection"]
                or not v["user"] or v["guard_ref"] or not b.root(l)
                or site.get("ends_slot") != l or site["macros"]
                or site["lowering"] not in ([], ["Desugaring(ForLoop)"])):
            continue
        if candidate := previous_break(b, n):
            start, jump = candidate
            if (jump in written and clean(b,b.events[start]["at"][0])
                    and destination(b,n,jump) == written[jump]):
                yield n, jump
            continue
        a = v["source"]["span"][0]
        z = site["span"][1]
        for jump, loop in written.items():
            if (jump[-1] == "continue" and loop[0] < a < jump[0] < jump[1] <= z <= loop[1]
                    and destination(b,n,jump) == loop and continues(b,n,jump,loop)):
                yield n, jump


def first_split(b, start, end):
    seen = set()
    k = start
    while k not in seen and k != end and clean(b, k):
        seen.add(k)
        g = b.blocks[k]
        if g.get("switch"):
            if len(g["targets"]) == 2 and not g.get("invalid"):
                return k
            return
        k = only(t for t,j in g["targets"] if not j and not b.blocks[t]["cleanup"])
        if k is None:
            return


def alternatives(b, n):
    """Read forward from the loop test, independently of how the
    producer computed predecessors. One test reaches this end
    immediately or tries another test. The remaining route cannot
    reach the end without a fresh iteration."""
    from rv3_paths import direct_outcome, loop_result
    e = b.events[n]
    goal = e["at"][0]
    if e["k"] not in ("ScopeEnd", "DropSite") or not clean(b,goal):
        return

    def split(k):
        if k is None:
            return
        a,c = b.blocks[k]["targets"]
        xs = [direct_outcome(b,k,x[0]) for x in (a,c)]
        if (any(not t or t[0] != "bool" for t in xs)
                or {t[1] for t in xs} != {True,False}):
            return
        take = only(t for t in xs if forced(b, t[3], goal))
        if take is not None:
            skip = next(v for v in xs if v != take)
            return take,skip

    def bypass(k, stop):
        work = [k]
        seen = set()
        while work:
            x = work.pop()
            if x == stop or x in seen:
                continue
            if x == goal or not b.blocks[x]["real"] or b.blocks[x]["cleanup"]:
                return False
            seen.add(x)
            work.extend(t for t,j in b.blocks[x]["targets"] if not j
                        and not b.blocks[t]["cleanup"] and t not in b.blocks[x].get("invalid", ()))
        return True

    for case in outcomes(b,goal):
        from rv3_passes import pattern_entry, while_body
        iterator = case[1] == "Some" and loop_result(b,case) is not None
        if not iterator and not while_body(b,case,goal,b.site(n)):
            continue
        head, start = case[2:4]
        if not iterator and case[0]=="variant":
            start = pattern_entry(b,case)
            if start is None:
                continue
        if not (pair := split(first_split(b,start,goal))):
            continue
        a, cont = pair
        if not (pair := split(first_split(b,cont[3],goal))):
            continue
        c, skip = pair
        if (a[2] != c[2] and cont in outcomes(b,c[2]) and bypass(skip[3],head)
                and (iterator or (forced(b,start,a[2]) and forced(b,cont[3],c[2])))
                and c[2] not in (a[3],goal) and case in outcomes(b,c[2])):
            yield a,c


def disjunction(b,n,terms):
    from rv3_paths import fits
    return any(fits(b,terms[0],a) and fits(b,terms[1],c) for a,c in alternatives(b,n))


def departure_line(b, n, kind, panel):
    """A lexical mark can refer to the jump row only when the
    compiler identifies that exit. A drop must end that same local."""
    e = b.events[n]
    physical = b.d.physical.get(panel)
    if physical is None:
        return False
    for i,q in departures(b):
        if q[-1] != kind or q[2] != physical:
            continue
        if i == n:
            return True
        if (e["k"] == "DropSite" and e["place"] == b.events[i]["place"]
                and e["normal"] == b.events[i]["at"]):
            return True
    return False


def interrupts(b,n,jump):
    """A jump in a let initializer can abandon it. Require that
    this storage occurrence never received a value."""
    l = b.events[n]["place"]["local"]
    a,z = b.v[l]["source"]["span"]
    if not any(r[4] == b.owner and a <= r[10] < r[11] <= z
               and r[0] <= jump[0] < jump[1] <= r[1] for r in b.d.hir["initializer"]):
        return False
    todo = [tuple(b.events[n]["at"])]
    seen = set()
    while todo:
        k,end = todo.pop()
        if (k,end) in seen:
            continue
        seen.add((k,end))
        for pos in reversed(range(end)):
            events = [b.events[i] for i in b.at.get(loc([k,pos]),())
                      if b.events[i]["place"]["local"] == l]
            if any(e["k"] in ("Assignment","CallResult") for e in events):
                return False
            if any(e["k"] == "ScopeEnd" for e in events):
                break
        else:
            todo.extend((p,j+1) for p,j in b.pred[k,0])
    return True


def endings(b, l, *, interrupted=None):
    name = b.root(l)
    if not name:
        return
    forms = {name+" goes out of scope.", name+" leaves scope.",
             "the scope for "+name+" ends here.", "end of scope for "+name+".",
             "the scope for "+name+" ends."}
    if interrupted:
        forms.clear()
    if interrupted is not False:
        forms.update(("execution leaves this scope without initializing "+name+".",
                      "scope ends without initializing "+name+"."))
    for t in b.participants[l]:
        m = t.m
        if m.role != "dot" or m.column != name or m.binding.name != name:
            continue
        for style, seq in enumerate(t.words):
            latest = ""
            for lead, text in seq:
                if lead:
                    latest = lead
                if text in forms or text[:1].lower()+text[1:] in forms:
                    yield m, style, latest


def branch(b,n,q,m,lead):
    from rv3_link_jumps import arm,decisions
    from rv3_paths import fits, joint, spelling
    from rv3_guard_transfers import committed, SUCCESS
    if lead == SUCCESS:
        return committed(b,n,q,m)
    if not check_path(b,n,m,lead):
        return False
    # Check the particular decision that executed this jump, not
    # just any condition on the way into its containing loop.
    tests = decisions(b,n,q)
    if not tests:
        return True
    # A named jump is independently checkable, both at its own
    # row and on a lexical closing dot. The former needs a statement
    # on this chosen arm. A continue must return to the chosen loop.
    # A break needs a matching result assignment on the exit path.
    link = re.fullmatch(r"On the (break|continue) at L(\d+), ",lead)
    if link and q[-1]==link[1]:
        from rv3_link_jumps import taken, break_value
        loop=destination(b,n,q)
        return bool(loop and m.line in (written_row(b,n),q[2])
            and b.d.physical.get(int(link[2]))==q[2]
            and [v for v in b.d.hir["jump"] if v[4]==b.owner and v[2]==q[2]
                 and v[-1]==q[-1]]==[q]
            and (taken(b,n,q,loop) if link[1]=="continue" else break_value(b,n,q)) is not None)
    # An if selecting a whole loop is not the test of a break
    # inside it. Its outcome, if printed, was checked above.
    _, scope = arm(b,q)
    if any(loop[4] == b.owner and scope[4] <= loop[0] <= q[0] < q[1] <= loop[1]
           for loop in b.d.hir["cycle"]):
        return True
    decision = tests[-1]
    cue = re.sub(r"^On the (?:break|continue) at L\d+, ", "", lead)
    test = re.fullmatch(r"(?:[Oo]n each pass where|[Ww]hen) (.+), ", cue)
    chosen = spelling(b,decision[2])
    if test:
        terms = test[1].split(" and ")
        if not fits(b,terms[-1],decision):
            return False
        if len(terms) == 1:
            return True
        # An earlier, completed loop can have used the very same
        # variable. Require a test in the current loop or an
        # enclosing arm, ending at the actual selecting edge.
        loop = destination(b,n,q)
        if not loop:
            return False
        def applies(k):
            x,y = b.sites[loc(b.blocks[k]["end"])]["span"]
            if any(r[4] == b.owner and r[0] <= x < y <= r[1] <= q[0]
                   for r in b.d.hir["cycle"]):
                return False
            return loop[0] <= x < y <= q[0] or any(
                owner == b.owner and leg[0] <= q[0] < q[1] <= leg[1]
                and leg[8] <= x < y <= leg[9] for (owner,_),leg in b.d.legs.items())
        cases = [c for c in outcomes(b,b.events[n]["at"][0]) if applies(c[2])]
        return joint(b,cases,terms,edge=decision[2:4])
    if decision[1] and chosen and cue in ("In the if "+chosen+" branch, ",
                                          "in the if "+chosen+" branch, "):
        return True
    if not decision[1] and cue in ("In the else branch, ","in the else branch, "):
        return any(owner == b.owner and arm[-1] == "else" and arm[0] <= q[0] < q[1] <= arm[1]
                   and tuple(b.sites[loc(b.blocks[decision[2]]["end"])]["span"]) == arm[8:10]
                   for (owner,_),arm in b.d.legs.items())
    return False


def visible_exit(b,n,q,m):
    from rv3_departures import routes
    from rv3_paths import lowered
    path = routes(b.d, b.d.bodies[b.owner])
    from rv3_guard_transfers import nested_jump
    if path.lane(m,q[:2]) or nested_jump(b,n,q,m):
        return True
    if m.line != q[2] or "/" in m.lane or m.lane in path.scopes or m.lane in path.failures:
        return False
    strokes = [e for k,e in b.d.strokes if k.lane == m.lane and k.handle == m.handle
               and k.binding == m.binding and k.role == "branch_line" and k.end == m.line]
    if not strokes:
        return False
    if arm := path.lowered.get(m.lane):
        # The Continue output from ? reaches past its written
        # expression. Prove this very switch and follow the visible
        # stroke from the successful arm to the current jump.
        return (arm[-2:] == ("question","Continue") and arm[1] <= q[0]
                and any(b.d.physical.get(int(e.get("data-rv-line"))) == arm[2] for e in strokes)
                and any(c[:2] == ("variant","Continue") and lowered(b,c,"QuestionMark")
                        and tuple(b.site(c[4])["callsite"]) == arm[:2]
                        for c in outcomes(b,b.events[n]["at"][0])))
    # A short exit stub has its own lane with no HIR arm id. It
    # departs the same column on this row, at a unique written exit.
    return (only(j for j in jumps(b) if j[2] == q[2]) == q
            and all(e.get("data-rv-exit-stub") == "true"
                    and b.d.physical.get(int(e.get("data-rv-line"))) == q[2]
                    and e.get("x1") != e.get("x2") and e.get("y1") != e.get("y2") for e in strokes))


def at_jump(b,n,q,choices):
    l=b.events[n]["place"]["local"]
    if not choices:
        # Losing the last visible sentence must not make the check
        # disappear. Point to another mark for the same binding.
        if b.participants[l]:
            b.d.flag(b.participants[l][0].m,"missing scope end at written jump",
                     [n,l,q[2],q[-1]])
        return
    for style in range(2):
        b.d.stats["scope ends at a jump"] += 1
        passed = []
        for m, mode, lead in choices:
            if (mode != style or m.line != m.end or m.endpoints != (m.handle,None)
                    or m.binding != b.binding(m,m.handle) or b.d.columns.get(m.handle) != m.column
                    or not visible_exit(b,n,q,m)):
                continue
            if m.line != q[2]:
                if m.line != written_row(b,n) or not lead.startswith("On the "+q[-1]+" at L"):
                    continue
            if branch(b,n,q,m,lead):
                passed.append(m)
        if not passed:
            fallback = next((m for m,s,_ in choices if s == style and m.line == q[2]), choices[0][0])
            b.d.flag(fallback,"scope end at written jump",[n,l,q[2],q[-1]],style)


def at_merge(b,n,choices):
    if not choices or not any(alternatives(b,n)):
        return
    for style in range(2):
        b.d.stats["fallthrough after nested tests"] += 1
        ok = [m for m,s,lead in choices if s == style and m.line == m.end == written_row(b,n)
              and re.fullmatch(r"When (.+) or (.+), ",lead) and check_path(b,n,m,lead)]
        if len(ok)!=1:
            b.d.flag(choices[0][0],"jump fallthrough condition",[n,written_row(b,n)],style)


def component_ends(b,l,exits):
    """An existing field caption must describe an actual end of its
    parent. In particular, a claim about the other pass on the closing
    brace cannot justify a scope claim for this exit."""
    name = b.root(l)
    if not name:
        return
    siblings = [i for i in b.users[l] if i not in exits and b.events[i]["k"] == "ScopeEnd"
                and not b.events[i]["place"]["projection"] and clean(b,b.events[i]["at"][0])
                and b.site(i).get("ends_slot") == l and not b.site(i)["macros"]]
    owners = list(endings(b,l))
    for t in b.participants[l]:
        m = t.m
        if not any("scope with " in s for s in m.words):
            continue
        valid = (m.column.startswith(name+".") and m.role == "dot" and m.line == m.end
                 and m.endpoints == (m.handle,None) and b.d.columns.get(m.handle) == m.column
                 and m.binding == b.binding(m,m.handle))
        for style, parts in enumerate(t.words):
            expected = " leaves scope with " if style else " goes out of scope with "
            want = m.column + expected + name + "."
            found = set()
            field = False
            for lead,text in parts:
                if "scope with " not in text:
                    continue
                field = True
                accepted = []
                # The lone end in an unconditional break already has
                # its own row. A second normal end requires a cue.
                if valid and text == want and (lead or (len(exits)==1 and not siblings)):
                    for n,q in exits.items():
                        if (visible_exit(b,n,q,m) and branch(b,n,q,m,lead)
                                and (m.line == q[2] or (m.line == written_row(b,n)
                                     and lead.startswith("On the "+q[-1]+" at L")))):
                            accepted.append(n)
                    for i in siblings:
                        if (m.line == written_row(b,i) and check_path(b,i,m,lead)
                                and any(s==style and a.line==m.line and w==lead
                                        for a,s,w in owners)):
                            accepted.append(i)
                origin = only(accepted)
                if origin is None or origin in found:
                    b.d.flag(m,"component scope at written jump",[l,text,accepted],style)
                    continue
                found.add(origin)
                b.d.stats["scope ends with parent at jump" if origin in exits
                          else "scope ends with parent on other pass"] += 1
            if not field:
                b.d.flag(m,"component scope at written jump",[l,want],style)


def inspect(d):
    if not d.hir["jump"]:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b=Body(d,raw,targets)
        exits=defaultdict(dict)
        for n,q in departures(b):
            l=b.events[n]["place"]["local"]
            if b.v[l]["names"] and not b.v[l]["source"]["lowering"]:
                exits[l][n]=q
        for l,ids in exits.items():
            component_ends(b,l,ids)
            for n,q in ids.items():
                at_jump(b,n,q,list(endings(b,l,interrupted=interrupts(b,n,q))))
            choices = list(endings(b,l))
            for n in b.users[l]:
                if n not in ids and b.events[n]["k"]=="ScopeEnd":
                    at_merge(b,n,choices)
