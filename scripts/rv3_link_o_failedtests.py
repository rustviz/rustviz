"""A checked negative edge at the end of an if with no written else.

A length comparison and a slice test have different HIR bounds.
Use the actual switch operand in either case. A dot on an older
if with the same wording does not locate this successor.
"""
from rv3_borrows import issued, issue_store
from rv3_calls import call
from rv3_contact import access_name, resolved_use
from rv3_end_origins import switch
from rv3_inventory import loc
from rv3_link_branch_ends import decision, heading as branch_heading, names, unique
from rv3_link_call_ends import continuous
from rv3_link_o_fallthrough import heading, location, surrounds, test
from rv3_link_o_projections import binding
from rv3_link_phases import reservation
from rv3_observe import LEND, READS, only, quote
from rv3_paths import length_test
from rv3_transfers import using


def compare(b, j, k):
    """Require the actual lhs String::len and the written usize on the right."""
    e = b.events[j]
    x, y = b.site(j)["span"]
    expr = only(h for h in b.d.hir["operation"] if h[:2] == (x, y) and h[4] == b.owner and h[-1] == "binary")
    if (not expr or e["operator"] != "Gt" or expr[6] != x or expr[11] != y
            or b.d.source[expr[7]:expr[10]].strip() != b">"):
        return
    args = list(b.peers(e["at"], READS))
    if any(b.events[u]["type"] != "usize" or b.site(u)["span"] != [x, y] for u in args):
        return
    left = only(u for u in args if b.events[u]["ordinal"] == 0)
    r = b.definition(left) if left is not None else None
    fn = call(b, r) if r is not None else None
    if (not fn or not fn.written or fn.written[:2] != expr[6:8] or fn.target() != "len"
            or fn.block["callee"] != "std::string::String::len" or b.events[r]["successor"] != [k, 0]):
        return
    if len(args) == 1 and e.get("usize") is not None:
        if (str(e["usize"]).encode() == b.d.source[expr[10]:y]
                and only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == expr[10:12])):
            return [left, r]
    if len(args) == 2 and e.get("usize") is None:
        right = only(u for u in args if b.events[u]["ordinal"] == 1)
        a = b.definition(right) if right is not None else None
        u = using(b, a) if a is not None else None
        if (u is not None and b.events[u]["k"] == "Copy" and not b.events[u]["place"]["projection"]
                and b.site(a)["span"] == list(expr[10:12])
                and resolved_use(b, b.events[u]["place"]["local"], b.site(a)["span"], True)):
            return [left, r, right, a, u]


def check(b, n):
    e = b.events[n]
    k, z = e["at"][0], e["successor"][0]
    block = b.blocks[k]
    s = b.site(n)
    if (not switch(b, n) or len(block["targets"]) != 2 or block["targets"] != block["checked_targets"]
            or not block["checked"] or block["invalid"] or e["imaginary"] or not block["real"]
            or e["successor"] != [z, 0] or s["macros"] or s["lowering"] or s["span"] != s["callsite"]):
        return
    other = only(dest for dest in block["targets"] if dest != e["successor"])
    no = decision(b, k, z)
    yes = decision(b, k, other[0]) if other and not other[1] else None
    if (not no or not yes or no[1] != yes[1]
            or any(b.blocks[u]["cleanup"] or not b.blocks[u]["real"] for u in (z, other[0]))):
        return
    read, j = no[1]
    op = b.events[j]
    if (no[0][:2], yes[0][:2]) == (("variant", "None"), ("variant", "Some")):
        if choice := test(b, n):
            return "None", choice[1]
        return
    if (no[0][:2] != ("bool", False) or yes[0][:2] != ("bool", True)
            or b.site(j)["span"] != s["span"] or b.site(j)["callsite"] != s["span"]
            or b.site(j)["macros"] or b.site(j)["lowering"] or op["type"] != "bool"
            or b.site(read)["span"] != s["span"]):
        return
    if op["op"] == "Operator" and op["k"] == "Assignment" and op["at"][0] == k:
        if op["operator"] == "Ge":
            cue = f"the L{b.site(j)['line']} slice is empty"
            if length_test(b, block["tested"], False, cue):
                return "slice", [read, j]
        elif via := compare(b, j, k):
            return "length", [read, j, *via]
    elif op["op"] == "Use" and op["constant"] and type(op.get("bool")) is bool:
        if (b.source(j) == str(op["bool"]).lower()
                and only(h for h in b.d.hir["literal"] if h[:2] == tuple(s["span"]) and h[4] == b.owner)):
            return "constant", [read, j]
    elif op["op"] == "Use" and (proof := test(b, n)):
        return "flag", proof[1]


def anchored(b, n, m, form, j):
    if (not m.hit or m.role != "dot" or m.endpoints != (m.handle, None) or m.end != m.line
            or not m.lane.endswith(".1") or m.lane != b.d.stroke_lanes.get(m.id) or not b.d.on_branch(m)):
        return
    legs = m.lane.split("/")
    lane = legs[-1]
    arm = b.d.legs.get((b.owner, lane[:-1] + "0"))
    if (not arm or arm[-1] != "if" or arm[4:8] not in b.d.hir["if"] or (b.owner, lane) in b.d.legs
            or not arm[1] == arm[5] or not m.line == arm[3] == arm[7] or b.d.source[arm[1]-1:arm[1]] != b"}"
            or not surrounds(b, legs[:-1], arm[4:6])
            or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and str(h[5]) + ".0" == lane[:-1] + "0"
                        and h[6] == 0 and h[:4]+h[7:] == arm)
            or any(h[4] == b.owner and str(h[5])+".1" == lane and h[6] for h in b.d.hir["leg"])
            or not any(s.hit and s.handle == m.handle and s.lane == m.lane and s.line == arm[6] and s.end == m.line
                       for s, _ in b.d.strokes)):
        return
    if form != "slice":
        return location(b, n, "None" if form == "None" else "false", j, m)
    span = tuple(b.site(n)["span"])
    pat = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[:2] == arm[8:10] and h[6:8] == span)
    target = b.sites[loc(b.events[n]["successor"])]
    if (pat and target["line"] == m.line and not target["macros"] and target["callsite"] == target["span"]
            and target["span"] == [arm[1]-1, arm[1]] and "ends_slot" in target):
        return "empty slice on the implicit failure edge"


def issue(b, n, i, form):
    q = b.events[i]
    if (b.rows[i]["rule"] or q["store"]["projection"] or only(b.peers(q["at"], LEND)) != i
            or not continuous(b, i, n)):
        return
    if q["k"] == "Reservation":
        if q["place"]["projection"] or q["fields"]:
            return
        phase = reservation(b, i)
        if phase and phase.method() and phase.invoke.args.get(1) == phase.move:
            return [*phase.cuts(), phase.invoke.result]
    elif form in ("slice", "length", "constant"):
        a = issue_store(b, i)
        if (a is not None and issued(b, a) == i and b.site(a) == b.site(i)
                and "activate" not in b.raw["loans"][q["loan"]]):
            return [i, a]


def find(b, n, i, form, j):
    q = b.events[i]
    kind = "immutable" if q["kind"] == "Shared" else "mutable"
    l = q["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (not binding(b, m.binding, l) or not (src := access_name(b, i, m))
                or not (row := anchored(b, n, m, form, j))):
            continue
        for suffix in names(b, i, n):
            stem = "[Tt]he " + kind + " borrow of " + quote(src + suffix + " ends")
            ctx = heading(b, n, "None" if form == "None" else "false")
            if form == "slice":
                ctx = branch_heading(b, n)
            hit = t.match(stem + r" here\.", stem + r"\.", context=ctx)
            if hit and unique(t, hit):
                yield hit, row


def run(b):
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or not b.root(e["place"]["local"])
                or not 0 <= e["loan"] < len(b.raw["loans"])
                or not (gate := check(b, n))):
            continue
        form, steps = gate
        i = only(u for kind in LEND for u in b.kind[kind] if b.events[u]["loan"] == e["loan"])
        if i is None or not (via := issue(b, n, i, form)):
            continue
        proof = only(find(b, n, i, form, steps[1]))
        if proof:
            hit, row = proof
            b.record([n], [hit], "loan ends when an if condition fails without a written else", via=[*via, *steps],
                     rows={b.by_target[hit[0]].m.line: row})
