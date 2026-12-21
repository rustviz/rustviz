"""The checker can stop tracking a possible loan on an Option's None edge.

Require a live and a bypass history to the test. The citation is on the
incoming None stroke. Its subject is the actual lender and, when named,
the original holder. The Option being tested has its own identity.
"""
import re

from rv3_end_origins import at_edge, switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, unique
from rv3_link_o_alternatives import explicit
from rv3_link_o_armentry import arms
from rv3_link_o_fallthrough import location, source, test
from rv3_link_o_latches import selection
from rv3_link_o_testends import denotation
from rv3_link_o_testlanes import holder
from rv3_link_payloads import agreement
from rv3_link_possible import distinct, histories, origin
from rv3_observe import only, quote
from rv3_paths import cycle, outcomes, written_row


def incoming(b, n):
    e = b.events[n]
    k, dest = e["at"][0], e["successor"][0]
    bb = b.blocks[k]
    pos = b.site(n)
    if (bb["end"] != e["at"] or e["successor"][1] or not bb["real"] or bb["cleanup"]
            or pos["span"] != pos["callsite"] or pos["macros"] or pos["lowering"]
            or cycle(b, k) or outcomes(b, k)):
        return
    take = decision(b, k, dest)
    if not take or take[0][:2] != ("variant", "None") or not selection(b, take[0]):
        return
    r, j = take[1]
    w = b.events[j]
    p = w["input"]
    site = b.site(j)
    if (w["k"] != "Assignment" or w["type"] != "isize" or w["place"] != bb["tested"]
            or site["lowering"] or site["macros"] or site["span"] != site["callsite"]
            or b.site(r) != pos or p["projection"] or not b.root(p["local"])
            or not b.v[p["local"]]["ty"].startswith("std::option::Option<") or source(b, j) != []
            or [(v["index"], v["name"], v["tag"]) for v in w["variants"]]
            != [(0, "None", "0"), (1, "Some", "1")]):
        return
    yes = only(t for tag, t in bb["switch"] if tag == "1")
    if yes is None or decision(b, k, yes) != (("variant", "Some", k, yes, j), [r, j]):
        return
    target = b.sites[loc(e["successor"])]
    if (target["macros"] or target["lowering"] or target["span"] != target["callsite"]
            or target["line"] <= written_row(b, n)):
        return
    if bb["otherwise"] == dest:
        if (bb["switch"] == [["1", yes]] and not bb["invalid"]
                and test(b, n) == ("None", [r, j])):
            return "When Rust matches None, ", [r, j], target
    else:
        other = bb["otherwise"]
        if (bb["switch"] == [["0", dest], ["1", yes]] and bb["invalid"] == [other]
                and not b.blocks[other]["targets"] and bb["targets"] == [[dest, 0], [yes, 0], [other, 0]]):
            return "In the None arm, ", [r, j], target


def identify(b, n, j, m, target):
    if (not m.lane.endswith(".1") or "/" in m.lane or m.line != target["line"]
            or m.line != m.end or b.d.stroke_lanes.get(m.id) != m.lane):
        return
    leg = b.d.legs.get((b.owner, m.lane))
    if not leg:
        return location(b, n, "None", j, m) == "implicit failure at the end of the if"
    labels = arms(b, n, m, leg)
    x, y = target["span"]
    return (labels and len(labels) == 2 and labels[1] == "None"
            and re.fullmatch(r"Some\((?:\w+|\(\w+, _\))\)", labels[0])
            and leg[0] <= x < y <= leg[1] and tuple(b.site(n)["span"]) == (leg[4], b.site(j)["span"][1])
            and b.d.source[leg[4]:b.site(j)["span"][0]].strip() == b"match")


def marks(b, i, n, suffix, cue, j, target):
    q = b.events[i]
    mode = "immutable" if q["kind"] == "Shared" else "mutable"
    for t in b.participants[q["place"]["local"]]:
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or not m.hit
                or not identify(b, n, j, m, target) or not (src := denotation(b, i, m))
                or not explicit(b, i, m) or not distinct(b, i, n, m, cue, suffix)):
            continue
        from rv3_link_o_redeclarations import declared_action
        t = declared_action(b, t, 1, q["store"]["local"] if suffix else None, holder=True)
        if not t:
            continue
        stem = quote("possible " + mode + " borrow of " + src + suffix)
        hit = t.match("the checker stops tracking a " + stem + r" here\.",
                      "a " + stem + r" ends\.", context=at_edge(b, n))
        if agreement(t, hit) == cue and unique(t, hit):
            yield hit


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (e["loan"] is None or b.rows[n]["rule"] or b.reasons[n] or e["imaginary"] or not switch(b, n)
                or not b.root(e["place"]["local"]) or not any("stops tracking a possible" in t.m.words[0]
                    for t in b.participants[e["place"]["local"]])):
            continue
        gate = incoming(b, n)
        if not gate:
            continue
        i = only(u for u in b.kind["Borrow"] if b.events[u]["loan"] == e["loan"])
        if (i is None or not (via := origin(b, i, n)) or not histories(b, i, n)
                or (suffix := holder(b, i, via[1])) is None
                or any(u != n and b.events[u]["successor"] == e["successor"]
                       for u in b.peers(e["at"], "LoanEnd", e["place"]))):
            continue
        cue, proof, target = gate
        hit = only(marks(b, i, n, suffix, cue, proof[1], target))
        if hit:
            b.record([n], [hit], "possible loan released on the incoming None edge",
                     via=via + proof, rows={target["line"]: "checked None entry"})
