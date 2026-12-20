"""Calls that take a two-phase borrow.

Identify each of the two cuts independently. In particular a pair of
methods sharing one caption needs two distinct loans, two corresponding
arguments and a proof that the calls exhaust one branch in the source.
"""
from dataclasses import dataclass

from rv3_arguments import sole
from rv3_borrows import edge_matches, mut_required
from rv3_calls import call
from rv3_inventory import loc, region_points
from rv3_link_issuance import at_lender, paired, reference, subject
from rv3_observe import only, quote, LEND
from rv3_paths import backward, check_path, direct_outcome, written_row
from rv3_transfers import noncopy


@dataclass(frozen=True)
class Phases:
    reserve: int
    store: int
    activate: int
    move: int
    end: int | None
    invoke: object

    def cuts(self):
        return self.reserve, self.store, self.activate, self.move

    def method(self):
        return self.invoke.written[-1] == "method"


def input_call(b, store, moved):
    """The sole argument supplied by this unnamed value, as written."""
    src, arg = b.events[store], b.events[moved]
    pos = arg.get("ordinal")
    if (arg.get("op") != "Call" or not pos or arg["place"] != src["place"]
            or b.definition(moved) != store or arg["type"] != src["type"]):
        return
    c = call(b, moved)
    if (not c or not c.written or c.args.get(pos) != moved
            or c.block.get("call_source") != "Normal" or c.site["macros"]
            or c.site["span"] != c.site["callsite"] or b.events[c.result].get("callable")
            or c.function not in c.names()):
        return
    formal = c.argument(pos - 1)
    actual = c.block["arguments"][pos - 1]
    if (not formal or list(formal[:2]) != actual["span"] or actual["macros"]
            or actual["callsite"] != actual["span"] or actual["span"] != b.site(store)["span"]):
        return
    return c


def returning(b, issue, c):
    result = b.events[c.result]
    return only(i for i in b.kind["LoanEnd"]
                if b.events[i]["at"] == result["at"]
                and b.events[i]["successor"] == result["successor"]
                and not b.rows[i]["rule"] and edge_matches(b, issue, i))


def phases(b, i):
    q = b.events[i]
    if b.root(q["place"]["local"]):
        return reservation(b, i)


def reservation(b, i):
    """Physical reservation and invocation. The caller must resolve the lender."""
    q = b.events[i]
    if q["k"] != "Reservation" or q["loan"] is None:
        return
    store = reference(b, i)
    if store is None or not b.events[store]["auto_ref"]:
        return
    moved = sole(b, store, {"Move"})
    if moved is None or not noncopy(b.events[moved]):
        return
    c = input_call(b, store, moved)
    if not c:
        return
    if c.written[-1] == "method":
        if not c.block.get("method") or b.events[moved]["ordinal"] != 1 or c.target() != c.function:
            return
    elif c.written[-1] != "call" or c.block.get("method") or not q["place"]["projection"]:
        return
    cut = b.events[c.result]["at"]
    active = only(n for n in b.kind["Activation"] if b.events[n]["loan"] == q["loan"])
    if (active is None or b.events[active]["at"] != cut or b.events[active]["place"] != q["place"]
            or b.raw["loans"][q["loan"]].get("activate") != cut
            or tuple(cut) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
        return
    return Phases(i, store, active, moved, returning(b, i, c), c)


def needs(actor, why):
    return ("[Tt]he call needs a mutable reference to " + quote(actor + why + "."),
            "[Tt]he call needs mutable access to " + quote(actor + why + "."))


def same_row(b, i):
    p = b.events[i]["place"]
    return [j for j in b.users[p["local"]] if b.events[j]["k"] in LEND
            and b.events[j]["place"] == p and b.events[j]["kind"] != "Shared"
            and written_row(b, j) == written_row(b, i)]


def arm_exit(b, phase, switch, truth):
    """An unbroken normal arm up to and including the method return."""
    here = b.events[phase.reserve]["at"][0]
    selected = direct_outcome(b, switch, here)
    if (not selected or selected[:2] != ("bool", truth)
            or backward(b, here, switch) != here):
        return
    seen = set()
    previous = b.blocks[switch]["end"]
    while here not in seen:
        if b.pred.get((here, 0)) != {tuple(previous)}:
            return
        seen.add(here)
        block = b.blocks[here]
        if not block["real"] or block["cleanup"] or block.get("invalid"):
            return
        after = only(dst for dst in block["targets"] if not b.blocks[dst[0]]["cleanup"])
        if not after or after[1] != 0:
            return
        if block["end"] == b.events[phase.activate]["at"]:
            if b.events[phase.end]["successor"] == after:
                return after[0]
            return
        previous = block["end"]
        here = after[0]


def exhaustive(b, left, right):
    """Both HIR legs, the exact test and its MIR successors, then one join."""
    if (not left.method() or not right.method() or left.end is None or right.end is None
            or left.invoke.function == right.invoke.function
            or b.events[left.reserve]["loan"] == b.events[right.reserve]["loan"]):
        return False
    arms = []
    for phase in (left, right):
        a, z = phase.invoke.site["span"]
        arm = only(leg for leg in b.d.hir["leg"]
                   if leg[4] == b.owner and leg[0] <= a < z <= leg[1])
        if not arm:
            return False
        arms.append(arm)
    first, second = arms
    if (first[5] != second[5] or first[7:-1] != second[7:-1]
            or first[6] != 0 or second[6] != 1 or first[-1] != "if" or second[-1] != "else"):
        return False
    switch = only(k for k, block in enumerate(b.blocks) if block.get("switch")
                  and tuple(b.sites[loc(block["end"])]["span"]) == first[11:13])
    if switch is None or len(b.blocks[switch]["targets"]) != 2:
        return False
    exits = (arm_exit(b, left, switch, True), arm_exit(b, right, switch, False))
    if None in exits or exits[0] == exits[1]:
        return False
    join = []
    for phase, at in zip((left, right), exits, strict=True):
        block = b.blocks[at]
        if (b.pred.get((at, 0)) != {tuple(b.events[phase.activate]["at"])}
                or tuple(b.sites[loc(block["end"])]["span"]) != first[7:9]
                or len(block["targets"]) != 1 or block.get("invalid")):
            return False
        join.append(block["targets"][0])
    return (join[0] == join[1] and join[0][0] not in exits and join[0][0] != switch
            and b.pred.get(tuple(join[0])) == {tuple(b.blocks[k]["end"]) for k in exits})


def either(b, first, second):
    first, second = sorted((first, second), key=lambda p: p.invoke.site["span"])
    if not exhaustive(b, first, second):
        return
    i = first.reserve
    p = b.events[i]["place"]
    if p["projection"]:
        return
    pair = first, second
    for t in b.participants[p["local"]]:
        m = t.m
        if m.lane or m.line != written_row(b, i) or not (actor := subject(b, i, m)):
            continue
        if (actor != subject(b, second.reserve, m)
                or not all(m.line == written_row(b, n) for ph in pair for n in ph.cuts())
                or not mut_required(b, m, p)):
            continue
        full, brief = needs(actor, f" (requires mut on {actor})")
        for one, two in (pair, pair[::-1]):
            which = one.invoke.function + " or " + two.invoke.function
            hit = t.match(
                [full, quote(f"Either {which} borrows {actor} mutably."),
                 quote(f"The mutable borrow of {actor} ends when the method returns.")],
                [brief, quote(f"Mutable borrow of {actor} for {which}."),
                 quote(f"Mutable borrow of {actor} ends on method return.")],
                context=lambda m, seq, j, width: [prefix for prefix, _ in seq[j:j+width]]
                == ["In either arm, ", "", ""])
            if hit:
                starts = [n for ph in pair for n in (ph.reserve, ph.store)]
                uses = [n for ph in pair for n in (ph.activate, ph.move)]
                ends = [ph.end for ph in pair]
                b.record(starts, [hit], "mutable receiver reserved in either arm", via=uses + ends)
                b.record(uses, [hit], "receiver activated by the method in each arm", via=starts + ends)
                b.record(ends, [hit], "mutable loans end at their respective method returns", via=starts + uses)
                return


def uninterrupted(b, ph):
    """No cancellation, loop or access to the receiver during reservation.

    A caption for a plain call cannot also explain why a visible
    argument read is allowed, or why a failed argument skips activation.
    Check every normal continuation, including both sides of a join.
    """
    first = b.events[ph.reserve]["at"]
    last = b.events[ph.activate]["at"]
    local = b.events[ph.reserve]["place"]["local"]
    work = [(first[0], False)]
    done, active = set(), set()
    while work:
        k, exiting = work.pop()
        if exiting:
            active.remove(k)
            done.add(k)
            continue
        if k in done:
            continue
        block = b.blocks[k]
        if k in active or not block["real"] or block["cleanup"]:
            return False
        start = first[1] + 1 if first[0] == k else 0
        stop = last[1] if last[0] == k else block["end"][1] + 1
        if start > stop or any(b.rows[j]["lane"] == "normal" and b.events[j]["place"]["local"] == local
                               for pos in range(start, stop)
                               for j in b.at.get(loc((k, pos)), ())):
            return False
        active.add(k)
        work.append((k, True))
        if k != last[0]:
            successors = [to for to, pos in block["targets"] if not b.blocks[to]["cleanup"]]
            if not successors or block.get("invalid"):
                return False
            work.extend((to, False) for to in successors)
    return last[0] in done


def ordinary(b, ph):
    i = ph.reserve
    p = b.events[i]["place"]
    if not uninterrupted(b, ph):
        return
    for t in b.participants[p["local"]]:
        m = t.m
        actor = subject(b, i, m)
        if not actor or not all(at_lender(b, j, m) for j in ph.cuts()):
            continue
        why = ""
        if "deref" not in p["projection"]:
            if not mut_required(b, m, p):
                continue
            why = " (requires mut on " + m.column.split(".")[0] + ")"
        name = ph.invoke.function
        returning_here = ph.end is not None
        forms = []
        if returning_here:
            forms.append(("[Tt]his call borrows " + quote(actor + " mutably."),
                          "[Mm]utable borrow of " + quote(actor + " for the call."), False, why))
        if ph.method():
            full = name + " borrows " + actor + " mutably"
            brief = "Mutable borrow of " + actor + " for " + name
            if returning_here:
                forms.append((quote(full + why + " until the call returns."),
                              quote(brief + why + " until return."), True, ""))
            elif why:
                forms.append((quote(full + why + "."), quote(brief + why + "."), False, ""))
            forms.append((quote(full + "."), quote(brief + "."), False, why))
        for explain, brief, duration, need in forms:
            hit = paired(b, i, t, explain, brief)
            if not hit:
                continue
            prefix = t.words[0][hit[1][0]][0]
            if not check_path(b, ph.activate, m, prefix):
                continue
            cites = [hit]
            if need:
                access = paired(b, i, t, *needs(actor, need))
                if not access or t.words[0][access[1][0]][0] != prefix:
                    continue
                cites.insert(0, access)
            if not duration and returning_here:
                base = "[Tt]he mutable borrow of " + quote(actor)
                end = paired(b, i, t, base + quote(f" ends when {name} returns."),
                             base + quote(f" ends on return from {name}."))
                if not end or t.words[0][end[1][0]][0] != prefix:
                    continue
                cites.append(end)
            reserve, store, active, move = ph.cuts()
            b.record([reserve, store], cites, "mutable call input reserved", via=[active, move, ph.end])
            b.record([active, move], cites, "mutable call input activated", via=[reserve, store, ph.end])
            if returning_here and not b.reasons[ph.end]:
                b.record([ph.end], cites, "mutable call input ends on return", via=ph.cuts())
            return


def mutable_calls(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        peers = same_row(b, i)
        if len(peers) == 2 and peers[0] == i and not b.reasons[peers[1]]:
            left, right = (phases(b, j) for j in peers)
            if left and right and uninterrupted(b, left) and uninterrupted(b, right):
                either(b, left, right)
        elif peers == [i] and (candidate := phases(b, i)):
            ordinary(b, candidate)
