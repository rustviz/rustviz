"""Storage ends and retained drops when leaving a loop body.

The HIR jump supplies a display row only after recovering its target and
its MIR route. For a continue, account for the actual switch selection
and the latch. For a for-loop break, check both the successful Iterator
step and the break result write. Require one whole retained value.
"""
import re

from rv3_boundaries import edges
from rv3_contact import anchors
from rv3_departures import routes
from rv3_link_branch_ends import decision
from rv3_link_exits import endpoint
from rv3_link_jumps import arm, backedge, break_value, destination
from rv3_link_o_fallthrough import source
from rv3_link_o_normal import retained
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_observe import READS, only, quote
from rv3_paths import check_path, direct_outcome, loop_result, outcomes, written_row
from rv3_scope_exits import forced


def selection(b, c):
    _, _, k, to, _ = c
    bb = b.blocks[k]
    return (bb["checked"] and bb["checked_targets"] == bb["targets"]
            and direct_outcome(b, k, to) == c and b.pred[to, 0] == {tuple(bb["end"])}
            and b.blocks[to]["real"] and not b.blocks[to]["cleanup"])


def matched(b, c, leg):
    """A single continue expression, with its own match pattern."""
    kind, variant, k, to, j = c
    bb = b.blocks[k]
    x, y = leg[8:10]
    span = b.d.source[x:y]
    u = only(b.peers(bb["end"], READS))
    if u is None:
        return
    read = b.events[u]
    site = b.site(u)
    if (site["span"] != site["callsite"] or site["macros"] or site["lowering"]
            or site["span"][0] != leg[4] or not leg[4] < site["span"][1] <= x
            or read["op"] != "SwitchInt" or read["ordinal"] or read["place"] != bb["tested"]
            or read["fields"] or not read["copy_type"] or read["place"]["projection"]):
        return
    if kind == "variant":
        proof = decision(b, k, to)
        trace = source(b, j)
        if (variant == "Err" and span == b"Err(_)" and proof and proof[0] == c
                and trace is not None and b.events[j]["input"]):
            return "When Rust matches Err, ", [*proof[1], *trace]
    elif kind == "test" and re.fullmatch(r"[iu](?:8|16|32|64|128|size)", read["type"]):
        table = bb["switch"]
        values = [key for key, target in table if target == to]
        if any(not re.fullmatch(r"0|[1-9][0-9]*", key) for key, _ in table):
            return
        if span == b"_" and not values and bb["otherwise"] == to and len(table) == 1:
            return "For values other than " + table[0][0] + ", ", [u]
        if len(values) == 1 and bb["otherwise"] != to and span == values[0].encode():
            return "When the " + values[0] + " arm runs, ", [u]


def conditions(b, cases, leg):
    """Only Some edges tested inside this if, in test order."""
    x, y = leg[8:10]
    tests = []
    for c in cases:
        if c[0] != "variant":
            return
        j = c[4]
        s = b.site(j)
        a, z = s["span"]
        if x <= a < z <= y:
            if c[1] != "Some" or s["macros"] or s["lowering"] or s["callsite"] != s["span"]:
                return
            tests.append((a, c))
    if len(tests) not in (1, 2):
        return
    clauses = sorted(h for h in b.d.hir["test"] if h[4] == b.owner and x <= h[0] < h[1] <= y)
    if (len(clauses) != len(tests) or clauses[0][0] != x or clauses[-1][1] != y
            or len(clauses) == 2 and b.d.source[clauses[0][1]:clauses[1][0]].strip() != b"&&"):
        return
    chain = []
    prev = None
    for (_, c), h in zip(sorted(tests), clauses, strict=True):
        _, _, k, to, j = c
        if not selection(b, c) or prev is not None and not forced(b, prev, k):
            return
        proof = decision(b, k, to)
        trace = source(b, j)
        if (not proof or proof[0] != c or trace is None or tuple(b.site(j)["span"]) != h[10:12]
                or tuple(b.site(proof[1][0])["span"]) != h[6:8]
                or tuple(b.site(proof[1][0])["callsite"]) != h[6:8]
                or b.site(proof[1][0])["macros"] or b.site(proof[1][0])["lowering"]
                or b.events[j]["at"][0] != k):
            return
        chain.extend([*proof[1], *trace])
        prev = to
    if prev == cases[-1][3]:
        return "On each pass where " + " and ".join(["matching Some"] * len(tests)) + ", ", chain


def continuing(b, i, jp, loop, cases, loc):
    if not loc or not backedge(b, i, loop):
        return
    lane, leg = loc
    if not only(h for h in b.d.hir["leg"] if h[4] == b.owner and f"{h[5]}.{h[6]}" == lane
                and h[:4] + h[7:] == leg):
        return
    if (not loop[0] <= leg[4] < leg[5] <= loop[1] or b.d.source[jp[0]:jp[1]] != b"continue"
            or b.d.source[jp[1]:leg[1]].strip(b" \t\n\r;}")
            or any(r != jp and r[4] == jp[4] and leg[0] <= r[0] < r[1] <= leg[1] for r in b.d.hir["jump"])):
        return
    if leg[-1] == "match" and leg[:4] == jp[:4] and leg[:4] in b.d.hir["arm"]:
        if proof := matched(b, cases[-1], leg):
            return (*proof, lane)
    if leg[-1] == "if":
        if proof := conditions(b, cases, leg):
            return (*proof, "")


def iteration(b, i, jp, loop, case, w):
    """The binding may select a tuple field inside the Some payload."""
    step = loop_result(b, case)
    value = break_value(b, i, jp)
    proof = decision(b, case[2], case[3])
    if (case[:2] != ("variant", "Some") or not proof or proof[0] != case
            or step is None or value is None or b.site(i)["lowering"] != ["Desugaring(ForLoop)"]
            or tuple(b.site(i)["callsite"]) != loop[:2] or tuple(b.site(step)["callsite"]) != loop[:2]
            or b.d.source[jp[0]:jp[1]] != b"break" or not b.reaches(step, case[4])):
        return
    write = b.events[w]
    use = only(b.peers(write["at"], READS))
    if use is None or write["op"] != "Use" or write["at"][0] != case[3]:
        return
    op = b.events[use]
    p = op["place"]
    if (op["k"] == "Move" and op["op"] == "Use" and op["move_out"] and not op["copy_type"]
            and op["ordinal"] == 0 and op["type"] == write["type"]
            and p["local"] == b.events[step]["place"]["local"] and b.reaches(step, use)
            and p["projection"][:2] == [{"downcast": 1}, {"field": 0}]
            and (len(p["projection"]) == 2 or len(p["projection"]) == 3 and "field" in p["projection"][2])):
        return "On each pass, ", [step, *proof[1], use, value], ""


def caption(b, i, n, jp, head, lane):
    l = b.events[i]["place"]["local"]
    for t, label in anchors(b, l):
        m = t.m
        if (m.endpoints != (m.handle, None) or not m.hit or m.lane != lane or m.line != jp[2]
                or m.line != m.end or not binding(b, m.binding, l)
                or b.binding(m, m.handle) != m.binding or not routes(b.d, b.raw).lane(m, jp[:2])
                or b.d.stroke_lanes.get(m.id, lane) != lane):
            continue

        from rv3_link_o_redeclarations import declared_action
        t = declared_action(b, t, 2, l)
        if not t:
            continue

        def path(mark, seq, start, width):
            return (seq[start][0] == head and not seq[start+1][0]
                    and check_path(b, i, mark, head) and check_path(b, n, mark, head))

        scope = quote(label) + r" goes out of scope\."
        hit = t.match([scope, r"Its resource is dropped\."],
                      [scope, r"Resource dropped\."], context=path)
        if agreement(t, hit) == head:
            yield hit


def proof(b, i, n, w, jumps):
    k = b.events[i]["at"][0]
    cases = outcomes(b, k)
    if not cases or not selection(b, cases[-1]) or not forced(b, cases[-1][3], k):
        return
    for jp in jumps:
        loc = arm(b, jp)
        loop = destination(b, n, jp)
        if (not loop or jp[:4] not in b.d.hir[jp[-1]] or loop != destination(b, i, jp)
                or any(x != jp and x[2] == jp[2] for x in jumps)):
            continue
        if jp[-1] == "continue":
            data = continuing(b, i, jp, loop, cases, loc)
        elif jp[-1] == "break" and not loc:
            data = iteration(b, i, jp, loop, cases[-1], w)
        else:
            continue
        if data:
            head, via, lane = data
            for hit in caption(b, i, n, jp, head, lane):
                yield jp, via, hit


def run(b):
    jumps = [j for j in b.d.hir["jump"] if j[4] == b.owner and j[-1] in ("break", "continue")]
    if not jumps:
        return
    graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
    for i in b.kind["DropSite"]:
        e = b.events[i]
        p, at = e["place"], e["at"]
        l = p["local"]
        bb = b.blocks[at[0]]
        if (b.rows[i]["rule"] or b.reasons[i] or e["replace"] or p["projection"] or not b.root(l)
                or not e["tracked"] or not e["drop_live"] or not e["glue"] or not e["normal"]
                or e["glue_paths"] != [p] or e["initialized"] != [p] or e["absent"] or e["drop_origins"]
                or not bb["checked"] or bb["cleanup"] or not bb["real"] or bb["end"] != at
                or not b.v[l]["needs_drop"] or not b.v[l]["user"] or b.v[l]["guard_ref"]
                or b.site(i)["macros"] or routes(b.d, b.raw).origins(at) != {None}
                or edges(b, at) != [tuple(e["normal"])] or b.pred[tuple(e["normal"])] != {tuple(at)}):
            continue
        w = only(b.defs[l])
        n = only(b.peers(e["normal"], "ScopeEnd", p))
        if (w is None or not b.reaches(w, i) or b.events[w]["place"] != p or n is None
                or b.reasons[n] or b.rows[n]["rule"] or b.site(n).get("ends_slot") != l
                or not endpoint(b, n) and b.site(n)["lowering"] != ["Desugaring(ForLoop)"]
                or b.site(n) != dict(b.site(i), ends_slot=l) or written_row(b, n) != written_row(b, i)):
            continue
        kept = retained(b, i, graph)
        if not kept or kept[0] != "whole":
            continue
        r, = kept[1]
        if b.events[r]["fields"] or b.events[r]["at"] != at:
            continue
        result = only(proof(b, i, n, w, jumps))
        if result:
            jp, via, hit = result
            b.record([i, r, n], [hit], "whole value leaves loop body on " + jp[-1],
                     via=[w, *via], rows={jp[2]: "checked " + jp[-1]})
