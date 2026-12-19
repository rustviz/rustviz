"""Loan ends while entering a selected arm.

A pattern can have a real one-successor terminator between the switch
and the body. Require that precise edge on the incoming HIR lane and
the corresponding choice in both views.
"""
import re

from rv3_borrows import issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, qualifier
from rv3_end_origins import entry
from rv3_inventory import loc
from rv3_link_branch_ends import decision, names
from rv3_link_call_ends import continuous
from rv3_link_o_boxonly import contrary
from rv3_link_o_options import fixed_input
from rv3_link_payloads import agreement
from rv3_link_possible import distinct, origin
from rv3_observe import READS, only, quote
from rv3_paths import fits, joint, outcomes, written_row


def arm(b, n, m):
    e = b.events[n]
    if (m.role != "dot" or not m.lane or m.line != m.end or m.line != written_row(b, n)
            or b.d.stroke_lanes.get(m.id) != m.lane
            or m.endpoints != (m.handle, None) or not m.binding
            or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
            or b.site(n)["macros"] or b.site(n)["callsite"] != b.site(n)["span"]):
        return
    lane = m.lane.split("/")
    leg = b.d.legs.get((b.owner, lane[-1]))
    if (not leg or leg[2] != m.line or leg[-1] not in ("match", "if")
            or any(not (outer := b.d.legs.get((b.owner, key)))
                   or not outer[0] <= leg[4] < leg[5] <= outer[1] for key in lane[:-1])):
        return
    if leg[-1] == "if" and not lane[-1].endswith(".0"):
        return
    here = b.blocks[e["at"][0]]
    if (e["at"] != here["end"] or e["at"][1] or here.get("callee") or here.get("switch")
            or here["targets"] != [e["successor"]] or e["successor"][1]):
        return
    return leg


def numeric(b, n, leg, case):
    """Match the actual SwitchInt tag and the HIR pattern at this edge."""
    e = b.events[n]
    _, _, k, to, _ = case
    block = b.blocks[k]
    if (e["at"] != [to, 0] or block["otherwise"] == to
            or tuple(b.site(n)["span"]) != leg[8:10] or leg[-1] != "match"):
        return
    tag = only(value for value, dest in block["switch"] if dest == to)
    read = only(b.peers(block["end"], READS))
    if read is None or not tag or not tag.isdecimal() or not fits(b, tag + " matches", case):
        return
    u = b.events[read]
    p = u["place"]
    l = p["local"]
    x, y = b.site(read)["span"]
    dst = b.sites[loc(e["successor"])]["callsite"]
    if (u["op"] != "SwitchInt" or u["ordinal"] != 0 or not u["copy_type"] or p["projection"]
            or p != block["tested"] or not re.fullmatch(r"[iu](?:size|8|16|32|64|128)", u["type"])
            or b.v[l]["ty"] != u["type"] or b.site(read)["macros"]
            or not leg[4] <= x < y <= leg[8] or not leg[0] <= dst[0] < dst[1] <= leg[1]):
        return
    via = [read]
    if not b.v[l]["arg"]:
        maker = only(b.defs[l])
        if (maker is None or b.events[maker]["k"] != "CallResult"
                or b.events[maker]["place"] != p or not b.reaches(maker, read)):
            return
        via.append(maker)
    elif b.defs[l]:
        return
    return "integer pattern", "In the " + tag + " arm, ", via


def receiver(b, j, methods):
    c = call(b, j)
    if (not c or c.block["callee"] not in {"std::option::Option::<T>::" + f for f in methods}
            or set(c.args) != {1}):
        return
    a = b.definition(c.args[1])
    i = issued(b, a) if a is not None else None
    if i is not None:
        return b.events[i]["place"], i


def earlier_none(b, n, j):
    """Do not infer feasibility from a checked edge through Option methods."""
    p = b.events[j]["input"]
    maker = only(u for u in b.defs[p["local"]] if b.events[u]["place"] == p and b.reaches(u, j))
    if maker is not None and b.events[maker]["k"] == "CallResult":
        through = receiver(b, maker, ("as_ref", "as_mut", "take"))
        if through:
            p, ref = through
            if (fixed := fixed_input(b, ref, p)) and fixed[0] == "None":
                return True
    for kind, val, k, to, _ in outcomes(b, b.events[n]["at"][0]):
        if kind != "bool" or not (test := decision(b, k, to)):
            continue
        f = test[1][1]
        if b.events[f]["k"] == "CallResult":
            earlier = receiver(b, f, ("is_none" if val else "is_some",))
            if earlier and earlier[0] == p:
                return True
    return False


def selected(b, n, m, leg, case):
    e = b.events[n]
    kind, val, k, to, _ = case
    if kind == "test":
        return numeric(b, n, leg, case)
    proof = decision(b, k, to)
    if not proof or proof[0] != case:
        return
    read, j = proof[1]
    at = e["at"]
    test = tuple(b.site(read)["span"])
    if kind == "bool":
        if (at != [to, 0] or leg[-1] != "match" or leg[8:10] != test
                or entry(b, n, m) != "empty slice arm" or b.site(j)["span"] != list(test)):
            return
        cue = "the L" + str(b.site(n)["line"]) + " slice is empty"
        if fits(b, cue, case):
            return "empty slice", cue, [read, j]
        return
    if kind != "variant" or val != "Some" or leg[-1] != "if":
        return
    src = b.events[j]["input"]
    if (src["projection"] or not b.v[src["local"]]["ty"].startswith("std::option::Option<")
            or b.site(j)["macros"] or b.site(read)["macros"]):
        return
    h = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == test
             and list(h[10:12]) == b.site(j)["span"] and leg[8] <= h[0] < h[1] <= leg[9])
    if not h or earlier_none(b, n, j):
        return
    if at == [to, 0] and tuple(b.site(n)["span"]) == test:
        dst = b.sites[loc(e["successor"])]["callsite"]
        if not leg[8] <= dst[0] < dst[1] <= leg[1]:
            return
        return "Some pattern", "matching Some", [read, j]


def receipt(b, i, n, t):
    m = t.m
    leg = arm(b, n, m)
    if not leg or not (name := access_name(b, i, m)):
        return
    cases = outcomes(b, b.events[n]["at"][0])
    proof = only((c, item) for c in cases if (item := selected(b, n, m, leg, c)))
    if not proof:
        return
    case, (mode, cue, via) = proof
    kind = "immutable" if b.events[i]["kind"] == "Shared" else "mutable"
    for suffix in names(b, i, n):
        stem = "[Tt]he " + quote(kind + " borrow of " + name + suffix + " ends")
        hit = t.match(stem + r" here\.", stem + r"\.", context=qualifier(b, n))
        prefix = agreement(t, hit)
        if not prefix or not distinct(b, i, n, m, prefix, suffix):
            continue
        if mode == "integer pattern":
            if prefix != cue:
                continue
        elif prefix == "In the Some arm, ":
            if cue != "matching Some" or len(cases) != 1:
                continue
        else:
            if not prefix.startswith("When ") or not prefix.endswith(", "):
                continue
            terms = prefix[5:-2].split(" and ")
            expected = "Rust matches Some" if cue == "matching Some" and len(cases) == 1 else cue
            if (len(terms) != len(cases) or terms[-1] != expected
                    or not joint(b, cases, terms, edge=case[2:4])):
                continue
        yield hit, mode, via


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        l = e["place"]["local"]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or not b.root(l)
                or not e["successor"] or edges(b, e["at"]) != [tuple(e["successor"])]
                or b.blocks[e["successor"][0]]["cleanup"]):
            continue
        i = only(j for j in b.kind["Borrow"] + b.kind["Reservation"] if b.events[j]["loan"] == e["loan"])
        if (i is None or not (steps := origin(b, i, n)) or not continuous(b, i, n)
                or contrary(b, n)):
            continue
        proof = only(q for t in b.participants[l] for q in receipt(b, i, n, t))
        if proof:
            hit, mode, via = proof
            b.record([n], [hit], "loan ends at arm entry, " + mode, via=[*steps, *via])
