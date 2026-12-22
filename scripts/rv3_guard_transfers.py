"""Check the handover from an attempted binding to the selected arm.

The guard local is a reference. It may be read long before the value
on the same pattern token is taken. Keep the two events apart even
when the pattern or the written jump has only one hover surface.
"""
import re
from dataclasses import dataclass

from rv3_contact import column
from rv3_guard_positions import identity, lender, on_attempt
from rv3_inventory import loc
from rv3_link_guards import selected_lane
from rv3_observe import Body, only, pointer_targets
from rv3_or_choices import choice
from rv3_paths import direct_outcome, outcomes, written_row
from rv3_transfers import noncopy, using

SUCCESS = "If the guard succeeds, "
RESTRICTION = "You can’t change *{} inside the guard."


@dataclass(frozen=True)
class Handover:
    view: int
    issue: int
    guard: tuple
    write: int
    read: int
    local: int
    name: str
    passed: int
    failed: int
    test: tuple


def real(b, k):
    z = b.blocks[k]
    return (z["real"] and not z["cleanup"] and z.get("checked")
            and z["targets"] == z.get("checked_targets"))


def releases(b, i):
    e = b.events[i]
    for n in b.kind["LoanEnd"]:
        end = b.events[n]
        successor = b.blocks[end["successor"][0]]
        if (end["loan"] == e["loan"] and not end["imaginary"] and end["place"] == e["place"]
                and real(b, end["at"][0]) and successor["real"] and not successor["cleanup"]
                and (tuple(end["at"]) in b.pred[tuple(end["successor"])]
                     or end["successor"] == [end["at"][0], end["at"][1]+1]
                     and end["at"][1] < b.blocks[end["at"][0]]["end"][1])):
            yield n, end


def type_of(e):
    # Exported local declarations use erased regions, operands
    # still carry borrowck inference variables.
    return re.sub(r"&'\?\d+ ", "&", e["type"])


def handovers(b):
    for n in b.kind["GuardView"]:
        info = identity(b, n)
        if not info:
            continue
        i, store, g, name = info
        issue = b.events[i]
        slot = issue["store"]["local"]
        for k in b.users[issue["place"]["local"]]:
            e = b.events[k]
            if (e["k"] not in ("Move", "Copy") or e["place"] != issue["place"]
                    or b.site(k)["span"] != b.site(i)["span"]
                    or b.site(k)["macros"] or b.site(k)["span"] != b.site(k)["callsite"]
                    or b.v[slot]["ty"] != "&" + type_of(e) or not b.reaches(store, k)):
                continue
            w = only(b.peers(e["at"], "Assignment"))
            if w is None or using(b, w) != k:
                continue
            dst = b.events[w]["place"]
            l = dst["local"]
            v = b.v[l]
            if (dst["projection"] or not v["user"] or v["guard_ref"] or b.root(l) != name
                    or v["ty"] != type_of(e) or not v.get("pattern") or v["pattern"]["macros"]
                    or tuple(v["pattern"]["span"]) != g[7:9]):
                continue
            to, pos = e["at"]
            pred = only(b.pred[to, 0])
            if not pred or not real(b, pred[0]) or not real(b, to):
                continue
            p = pred[0]
            sig = b.sites[loc(pred)]
            test = direct_outcome(b, p, to)
            if (not test or test[:2] != ("bool", True) or test not in outcomes(b, to)
                    or sig["macros"] or tuple(sig["span"]) != g[:2]):
                continue
            # The release on rejection must belong to this decision.
            # In particular an early exit from the guard does not count.
            yes = only(j for j, q in releases(b, i) if q["at"][0] == to
                       and q["successor"] == [to, q["at"][1] + 1] and q["successor"][1] <= pos)
            no = only(j for j, q in releases(b, i) if tuple(q["at"]) == pred
                      and q["successor"][1] == 0
                      and direct_outcome(b, p, q["successor"][0]) ==
                      ("bool", False, p, q["successor"][0], None))
            if yes is not None and no is not None:
                yield Handover(n, i, g, w, k, l, name, yes, no, test)


def ends(src, style):
    return "the immutable borrow of " + src + (" ends." if style else " ends here.")


def dots(b, l):
    for t in b.participants[l]:
        m = t.m
        if (m.role == "dot" and m.endpoints == (m.handle, None) and m.line == m.end
                and m.binding and m.binding.local == l and m.binding == b.binding(m, m.handle)
                and b.d.columns.get(m.handle) == m.column == b.root(l)):
            yield t


def immediate(b, h):
    """A direct break drops the new binding before leaving the arm."""
    g = h.guard
    leg = b.d.legs.get((b.owner, f"{g[5]}.{g[6]}"))
    if not leg or g[3] != leg[2] or leg[2] != leg[3]:
        return
    jump = only(j for j in b.d.hir["jump"] if j[4] == b.owner and j[:4] == leg[:4]
                and j[-1] == "break")
    if not jump:
        return
    e = b.events[h.read]
    dst = b.events[h.write]["place"]
    if not noncopy(e) or not e["place"]["projection"]:
        return
    for k in b.users[h.local]:
        q = b.events[k]
        if (q["k"] != "DropSite" or q["place"] != dst or not q["drop_live"] or q["replace"]
                or not q["tracked"] or not q["glue"] or dst not in q["initialized"]
                or q["at"][0] != e["at"][0] or q["at"][1] <= e["at"][1]
                or written_row(b, k) != leg[2] or not q.get("normal")
                or only(b.peers(q["normal"], "ScopeEnd", dst)) is None):
            continue
        if any(p != h.write and b.events[p]["at"][0] == q["at"][0]
               and e["at"][1] <= b.events[p]["at"][1] < q["at"][1] for p in b.defs[h.local]):
            continue
        return jump


def committed(b, n, jump, m):
    """Establish the condition on an exit dot at the break itself."""
    e = b.events[n]
    for h in handovers(b):
        if (immediate(b, h) == jump and e["k"] == "ScopeEnd"
                and b.events[h.read]["place"]["local"] == e["place"]["local"]
                and h.test in outcomes(b, e["at"][0]) and m.line == jump[2]
                and m.lane and on_attempt(b, h.guard, m)):
            return True
    return False


def nested_jump(b, n, jump, m):
    """A jump inside a guard precedes the arm body. Require both
    visible legs, the guard's lexical span and this guard's loan end
    on the selected test. The loop destination is checked separately."""
    if m.line != jump[2] or jump[-1] != "continue" or m.lane.count("/") != 1:
        return False
    outer, inner = m.lane.split("/")
    arm = b.d.legs.get((b.owner, inner))
    if not arm or arm[-1] != "if" or not arm[0] <= jump[0] < jump[1] <= arm[1]:
        return False
    e = b.events[n]
    for v in b.kind["GuardView"]:
        info = identity(b, v)
        if not info:
            continue
        i, _, g, _ = info
        if (outer != f"{g[5]}.{g[6]}" or not g[0] <= arm[4] < arm[5] <= g[1]
                or b.events[i]["place"]["local"] != e["place"]["local"]):
            continue
        for _, q in releases(b, i):
            p = q["at"][0]
            test = ("bool", True, p, q["successor"][0], None)
            if (q["at"] == b.blocks[p]["end"] and q["successor"][1] == 0
                    and tuple(b.sites[loc(q["at"])]["span"]) == arm[8:10]
                    and test in outcomes(b, e["at"][0])):
                return True
    return False


def judge(b, l, style, issue, proof, valid):
    b.d.stats[issue] += 1
    if valid:
        return
    candidates = b.participants[l]
    if candidates or b.d.marks:
        mark = candidates[0].m if candidates else b.d.marks[0]
        b.d.flag(mark, issue, [b.body, l, proof], style)
    else:
        raise ValueError(f"no reachable mark for {issue}")


def ordinal(b, h, c):
    """Project a loan through its downcast. On two alternatives with
    a common destination, require a separate receipt *for each read*.
    Even a unique projected name does not say that the guard passed."""
    g = h.guard
    e = b.events[h.read]
    l = e["place"]["local"]
    left = list(dots(b, l))
    right = list(dots(b, h.local))
    if (e["k"] != "Copy" or not e["copy_type"] or c.local != h.local
            or c.write != h.write or c.name != h.name or not e["place"]["projection"]
            or g[2] != g[3] or written_row(b, h.read) != g[2]
            or c.start != g[7] or c.stop != g[8]):
        return
    label = f" for the {c.label} pattern, "
    yes = "If the guard passes" + label
    no = "If the guard fails" + label
    src = only({desc for t in left if (desc := lender(b, h.issue, h.view, t.m))})
    if not src or not b.root(l):
        return
    for style in range(2):
        release = ends(src, style)
        copied = "copy from " + src + "." if style else "this copies " + src + "."
        supply = (f"a copy of {src} supplies {h.name}." if style
                  else f"this provides a copy of {src} for {h.name}.")
        receive = (f"store a copy of {src} in {h.name}." if style
                   else f"{h.name} receives a copy of {src}.")
        def occurrences(items, text):
            return [(t, j, lead) for t in items for j, (lead, s) in enumerate(t.words[style])
                    if s == text and t.m.line == g[3]]
        success = only(occurrences(left, copied))
        reject = only(z for z in occurrences(left, release) if z[2] == no)
        receipt = only(occurrences(right, receive))
        start = only((t, lead) for t in left if t.m.line == g[3] and on_attempt(b, g, t.m)
                     for lead, s in t.words[style] if src in s and "guard" in s and
                     "for " + h.name in s and "reassignment" in s)
        variant = src.removeprefix("the ").partition(" part of ")[0]
        ok = (success and reject and receipt and start and start[1] in
              (c.prefix, f"When Rust matches {variant}, ", f"In the {variant} arm, ")
              and len(occurrences(left, release)) == 2 and len(occurrences(left, supply)) == 1)
        if ok:
            t, j, lead = success
            f, _, _ = reject
            k, _, r = receipt
            ok = (j > 0 and t.words[style][j-1:j+2] ==
                  [(yes, release), (yes, copied), (yes, supply)] and r == yes
                  and t.m.lane and on_attempt(b, g, t.m)
                  and f.m.lane and selected_lane(b, g, f.m, g[6]+1) and b.d.on_branch(f.m)
                  and selected_lane(b, g, k.m, g[6]) and b.d.on_branch(k.m)
                  and all(lender(b, h.issue, h.view, x.m) == src for x in (start[0], t, f)))
        judge(b, l, style, "guarded alternative and transfer",
              [h.issue, h.passed, h.failed, c.read, c.write, src, yes], ok)


def moving(b, h):
    g = h.guard
    e = b.events[h.read]
    l = e["place"]["local"]
    name = b.root(l)
    jump = immediate(b, h)
    if (not name or not noncopy(e) or g[3] <= g[2] or e["place"]["projection"] and not jump
            or written_row(b, h.issue) >= g[3]):
        return
    left = list(dots(b, l))
    right = list(dots(b, h.local))
    src = only({desc for t in left if (desc := lender(b, h.issue, h.view, t.m))})
    if not src:
        return
    for style in range(2):
        release = (SUCCESS, ends(src, style))
        taking = only((t, j) for t in left for j, step in enumerate(t.words[style])
                      if step == release and t.m.line == g[3] and t.m.lane
                      and on_attempt(b, g, t.m) and lender(b, h.issue, h.view, t.m) == src)
        ok = False
        if taking:
            t, j = taking
            next_words = t.words[style][j+1:]
            if jump:
                taken = (f"The {src.removeprefix('the ')} moved out." if style else
                         f"Moving {src} out means you can’t use {name} as a whole.")
                exit_text = name + (" leaves scope." if style else " goes out of scope.")
                # A successful transfer and the conditional scope
                # end each state their own condition. Preserve the
                # unqualified continuation within the same clause.
                expected = [(SUCCESS, taken[0].lower()+taken[1:])]
                if style:
                    expected.append(("", f"You can’t use {name} as a whole."))
                expected.append((SUCCESS, exit_text))
                ok = next_words[:len(expected)] == expected
            else:
                moved = (f"{src} moved to {h.name}." if style else
                         f"{src}’s " + ("value" if b.v[l]["ref"] else "resource")
                         + f" has moved to {h.name}.")
                denial = "Unusable" if style else "You can’t use " + src
                # When this dot also explains the type, the type fact
                # has no condition. Require the condition on both
                # events, so it cannot be read across the wrong clause.
                lead = SUCCESS if type_of(e) == "std::string::String" else ""
                ok = (len(next_words) >= 2 and next_words[0] == (lead, moved)
                      and next_words[1][0] == "" and next_words[1][1].startswith(denial)
                      and not any(m.line < g[3] and on_attempt(b, g, m) and
                                  any(denial in s or moved in s for _, s in z.words[style])
                                  for z in left if (m := z.m).line >= g[9]))
        judge(b, l, style, "guard release before transfer",
              [h.issue, h.passed, h.read, g[3], src], ok)
        if jump and type_of(e) == "std::string::String":
            received = (h.name + (" gets " if style else " now holds ")
                        + f"a String moved from {src}.")
            seen = only((t, j) for t in right for j, (_, s) in enumerate(t.words[style])
                        if s == received)
            drop = "Resource dropped." if style else "Its resource is dropped."
            ok = (seen and seen[0].m.line == jump[2] and selected_lane(b, g, seen[0].m, g[6])
                  and seen[0].words[style][seen[1]:seen[1]+3] ==
                  [(SUCCESS, received), (SUCCESS, h.name + " goes out of scope."), ("", drop)])
            judge(b, h.local, style, "receipt before guarded exit",
                  [h.read, h.write, jump, src], ok)


def freeze(b):
    # RefForGuard stores a shared loan *of a mutable reference*
    # created by this very pattern. That loan can end at a call in
    # the guard. The restriction lasts for the rest of the guard.
    for v in b.kind["GuardView"]:
        info = identity(b, v)
        if not info:
            continue
        i, j, g, name = info
        q = b.events[i]
        l = q["place"]["local"]
        decl = b.v[l]
        if (q["place"]["projection"] or not decl["ref"] or decl["immutable_ref"]
                or not decl["user"] or decl["guard_ref"] or b.root(l) != name
                or not decl.get("pattern") or tuple(decl["pattern"]["span"]) != g[7:9]):
            continue
        for k, e in releases(b, i):
            bb = b.blocks[e["at"][0]]
            a, z = b.site(k)["span"]
            end = written_row(b, k)
            if (not bb.get("method") or not bb.get("callee") or e["at"] != bb["end"]
                    or not g[0] <= a < z < g[1] or not g[2] < end < g[3]
                    or not b.reaches(j, k)):
                continue
            reason = RESTRICTION.format(name)
            for style in range(2):
                views = [(t, pos) for t in dots(b, l) if on_attempt(b, g, t.m)
                         for pos, step in enumerate(t.words[style]) if step == ("", reason)]
                start = only(z for z in views if z[0].m.line == written_row(b, i))
                stop = only(z for z in views if z[0].m.line == end)
                call = bb["callee"].split("::")[-1]
                text = (f"the immutable borrow of {name} ends " +
                        (f"on return from {call}." if style else f"when {call} returns."))
                ok = (start and stop and stop[1] > 0 and
                      stop[0].words[style][stop[1]-1][1].lower() == text.lower())
                judge(b, l, style, "guard restriction after loan",
                      [i, k, end, g[3], call], ok)


def inspect(d):
    if not d.hir["guard"]:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d, raw, targets)
        for h in handovers(b):
            c = choice(b, h.read)
            if c:
                ordinal(b, h, c)
            else:
                moving(b, h)
                projected_interval(b, h)
        freeze(b)

def projected_interval(b, h):
    """No dot at the issue on the matching lane. Check an interval
    from the exact pattern to the first dereference of its borrowed
    view. The failed release is a separate event on another lane."""
    g = h.guard
    e = b.events[h.read]
    if not (noncopy(e) and e["place"]["projection"] and b.v[h.local]["ref"]
            and not b.v[h.local]["immutable_ref"] and g[2] < g[3]):
        return
    issue = b.events[h.issue]
    l = issue["place"]["local"]
    j = only(b.peers(issue["at"], "Assignment", issue["store"]))
    if j is None or not b.root(l):
        return
    first = only(k for k in b.users[issue["store"]["local"]] if b.events[k]["k"] == "Borrow"
                 and b.events[k]["place"]["projection"] == ["deref", "deref"]
                 and b.events[k]["at"][0] == issue["at"][0] and b.reaches(j, k))
    if first is None:
        return
    a, z = b.site(first)["span"]
    end = written_row(b, first)
    if not g[0] <= a < z < g[1] or not g[2] < end < g[3]:
        return
    from rv3_guard_positions import evidence
    owned = list(dots(b, l))
    src = only({desc for t in owned if (desc := lender(b, h.issue, h.view, t.m))})
    if not src:
        return
    # The issue can be carried by an ordinary dot, or by this
    # restricted interval ending at the real projected access.
    for style in range(2):
        start = []
        for t in b.participants[l]:
            m = t.m
            if m.line != written_row(b, h.issue) or not on_attempt(b, g, m):
                continue
            if m.role == "dot":
                if list(evidence(b, h.view, t)):
                    start.append(t)
                continue
            if (m.role != "branch_line" or not m.lane or m.end != end
                    or m.endpoints != (m.handle, None) or column(b, l, m) != b.root(l)
                    or lender(b, h.issue, h.view, m) != src):
                continue
            text = (f"the guard borrows {src} immutably for {h.name}, preventing reassignment."
                    if style else f"the guard’s immutable borrow of {src} for {h.name} prevents reassignment.")
            variant = src.removeprefix("the ").partition(" part of ")[0]
            if t.words[style].count((f"In the {variant} arm, ", text)) == 1:
                start.append(t)
        failed = only(t for t in owned if t.m.line == written_row(b, h.failed) and t.m.lane
                      and selected_lane(b, g, t.m, g[6]+1) and b.d.on_branch(t.m)
                      and ("On this path, ", ends(src, style)) in t.words[style])
        # At the success row and on any common dot at the
        # end of the match the partial move is conditional.
        leg = b.d.legs[b.owner, f"{g[5]}.{g[6]}"]
        part = (f"The {src.removeprefix('the ')} moved out." if style else
                f"Moving {src} out means you can’t use {b.root(l)} as a whole.")
        conditional = part[:1].lower() + part[1:]
        committed = only(t for t in owned if t.m.line == g[3] and t.m.lane
                         and on_attempt(b, g, t.m)
                         and t.words[style][:2] == [(SUCCESS, ends(src, style)), (SUCCESS, conditional)])
        joined = [t for t in owned if t.m.line == leg[7] and not t.m.lane]
        # The common mark is optional. Any claim that it moved the
        # component must refer to the very same arm.
        correct = all((SUCCESS, conditional) in t.words[style] for t in joined
                      if any("moved out" in s or "moving " in s.lower() for _, s in t.words[style]))
        judge(b, l, style, "guarded projection outcome",
              [h.issue, h.passed, h.read, g[3], leg[7]], committed and correct)
        judge(b, l, style, "guarded projection interval",
              [h.issue, first, end, h.failed, h.passed, src], only(start) and failed)
