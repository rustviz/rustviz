"""A whole String leaves the loop at a written break.

Check the actual result slot, the unique initialization reaching
the exit, and the entire drop and StorageDead pair after that write.
A condition in a closure uses the HIR owner of the expression, with
both locals and the physical stroke resolved in the closure body.
"""
from rv3_borrows import issued, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import resolved_use
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_jumps import arm, decisions, identified, route
from rv3_link_o_cycles import header
from rv3_link_o_latches import selection
from rv3_link_o_questionends import attached
from rv3_link_o_residualdrops import destruction
from rv3_link_o_tempends import checked
from rv3_link_reused_fields import read
from rv3_observe import READS, only
from rv3_paths import check_path, loop_result, outcomes
from rv3_transfers import noncopy


STRING = "std::string::String"


def formatted(b, w):
    """Follow the formatter result through the must_use call."""
    wrap = call(b, w)
    mac = macro_call(b, w)
    if (not wrap or not mac or mac[1] != "format" or wrap.block["callee"] != "std::hint::must_use"
            or set(wrap.args) != {1} or b.events[w]["type"] != STRING):
        return
    move = wrap.args[1]
    result = b.definition(move)
    if result is None:
        return
    create = call(b, result)
    if (create and create.block["callee"] == "std::fmt::format" and noncopy(b.events[move])
            and macro_call(b, move) == mac == macro_call(b, result)
            and b.events[result]["type"] == b.events[move]["type"] == STRING
            and checked(b, create.block["end"][0]) and checked(b, wrap.block["end"][0])
            and b.events[result]["successor"] == [wrap.block["end"][0], 0]):
        return result, move


def operand(b, i, span):
    """The Eq input must be the exact HIR use, including a mut binder."""
    e = b.events[i]
    j = b.definition(i)
    if (j is None or e["op"] != "Operator" or e["k"] != "Move" or not e["move_out"]
            or e["type"] != "usize" or not e["copy_type"] or b.events[j]["op"] != "Use"):
        return
    src = only(b.peers(b.events[j]["at"], READS))
    if src is None:
        return
    q = b.events[src]
    l = q["place"]["local"]
    key = only(k for k in b.addressed.values() if k.body == b.body and k.local == l)
    if (not key or key.name != b.root(l) or [key.start, key.stop] != b.v[l]["source"]["span"]
            or q["k"] != "Copy" or q["op"] != "Use" or q["ordinal"] or q["place"]["projection"]
            or q["type"] != e["type"] or not q["copy_type"] or q["move_out"]
            or b.site(src) != b.site(j) or b.site(src)["macros"] or b.site(src)["lowering"]
            or b.site(src)["span"] != b.site(src)["callsite"] or tuple(b.site(src)["span"]) != span
            or b.source(src) != key.name):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[-1] == key.name
               and h[:2] == span and key.start <= h[5] < h[6] == key.stop)
    if (use and b.d.source[key.start:use[5]].strip() in (b"", b"mut")
            and only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[-1] == key.name and h[:2] == use[5:7])
            and only(h for h, k in b.addressed.items() if k == key and {span, use[5:7]} <= b.d.tokens.get(h, set()))):
        return key.name, [i, j, src]


def equal(b, n, jp, loop, w, br, cases):
    jump = b.events[br]
    slot = jump["place"]["local"]
    if (not b.scratch(slot) or tuple(b.v[slot]["source"]["span"]) != loop[:2] or jump["type"] != "()"
            or jump["at"][0] != b.events[n]["at"][0] or len(cases) != 1 or cases[0][:2] != ("bool", True)
            or not selection(b, cases[0]) or decisions(b, n, jp) != cases or not (made := formatted(b, w))):
        return
    if b.raw["kind"] == "Closure":
        closure = only(h for h in b.d.hir["closure"] if h[0] == b.raw["source"]["span"][0])
        if not closure or not closure[0] < loop[0] < loop[1] < closure[1]:
            return
    lane, leg = arm(b, jp)
    if (not only(h for h in b.d.hir["leg"] if h[4] == b.owner and f"{h[5]}.{h[6]}" == lane
                 and h[:4] + h[7:] == leg) or leg[-1] != "if" or leg[4:8] not in b.d.hir["if"]):
        return
    k, to = cases[0][2:4]
    proof = decision(b, k, to)
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[:4] == leg[8:12] and h[-1] == "binary")
    if (not proof or not op or b.d.source[op[7]:op[10]].strip() != b"==" or to != jump["at"][0]
            or b.events[w]["successor"] != [k, 0]):
        return
    switch, value = proof[1]
    e = b.events[value]
    args = list(b.peers(e["at"], READS))
    if (e["op"] != "Operator" or e["operator"] != "Eq" or tuple(b.site(value)["span"]) != op[:2]
            or b.site(value)["macros"] or b.site(value)["lowering"] or b.definition(switch) != value
            or len(args) != 2 or [b.events[i]["ordinal"] for i in args] != [0, 1]):
        return
    left = operand(b, args[0], op[6:8])
    right = operand(b, args[1], op[10:12])
    if left and right and left[0] != right[0]:
        return f"When {left[0]} == {right[0]}, ", lane, [*made, *proof[1], *left[1], *right[1]]


def exhausted(b, cases, loop):
    """None from Iterator::next and None from a later while-let."""
    if len(cases) != 2 or any(c[:2] != ("variant", "None") or not selection(b, c) for c in cases):
        return
    first, second = cases
    _, _, k, leave, _ = first
    other = only(d for d, pos in edges(b, b.blocks[k]["end"]) if d != leave and not pos)
    choice = decision(b, k, other) if other is not None else None
    before = header(b, choice[0]) if choice else None
    after = header(b, second)
    if (not before or not after or not before[1] or after[1] or before[0][1] >= after[0][0]
            or after[0][1] >= loop[0] or choice[0][:2] != ("variant", "Some")
            or loop_result(b, first) != before[2][-1] or loop_result(b, second) is not None
            or not selection(b, choice[0]) or outcomes(b, second[2]) != [first]):
        return
    return [*before[2], *after[2]]


def length(b, n, jp, loop, w, br, cases):
    dest = b.events[br]
    l = b.events[n]["place"]["local"]
    c = call(b, br)
    if (not c or not c.written or c.written[-1] != "method" or c.target() != "len"
            or c.block["callee"] != "std::string::String::len" or set(c.args) != {1} or not c.argument(0)
            or dest["type"] != "usize" or dest["successor"] != [b.events[n]["at"][0], 0] or arm(b, jp)
            or b.events[w]["callee"] != "std::convert::From::from" or b.site(w)["macros"]
            or b.site(w)["span"] != b.site(w)["callsite"] or b.events[w]["successor"] != [dest["at"][0], 0]
            or not (path := exhausted(b, cases, loop))):
        return
    var = b.v[dest["place"]["local"]]
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:4] == loop[:4])
    sent = c.args[1]
    a = b.definition(sent)
    i = issued(b, a) if a is not None else None
    if (not var["user"] or not init or init[10:12] != tuple(var["source"]["span"]) or i is None
            or b.events[i]["kind"] != "Shared" or b.events[i]["place"] != b.events[n]["place"]
            or b.events[sent]["type"] != b.events[a]["type"] or tuple(b.site(i)["span"]) != c.argument(0)[:2]
            or not resolved_use(b, l, b.site(i)["span"], True)):
        return
    end = only(h for h in b.peers(dest["at"], "LoanEnd") if b.events[h]["successor"] == dest["successor"]
               and continuous(b, i, h))
    if end is not None:
        return "When iteration ends and Rust matches None, ", "", [*path, sent, a, end, i]


def receipt(b, n, jp, head, lane, via):
    l = b.events[n]["place"]["local"]
    for t in b.participants[l]:
        m = t.m
        if (m.line != jp[2] or not m.hit or m.lane != lane or not b.d.on_branch(m)
                or b.d.stroke_lanes.get(m.id, "") != lane or not identified(b, l, m)
                or not (label := attached(b, l, m)) or m.symbols != (label, "") or not check_path(b, n, m, head)
                or not any(s.handle == m.handle and s.lane == lane and s.line <= m.line <= s.end
                           and s.role == ("branch_line" if lane else "line") for s, _ in b.d.strokes)):
            continue
        long, brief = [], []
        if not lane:
            if tuple(b.site(via[-1])["span"]) not in b.d.tokens[m.handle]:
                continue
            term = f"the immutable borrow of {label} ends"
            long.append(term + " when len returns.")
            brief.append(term + " on return from len.")
        out = label + " goes out of scope."
        if hit := read(t, head, [*long, out, "Its resource is dropped."], [*brief, out, "Resource dropped."]):
            yield hit


def run(b):
    jumps = [h for h in b.d.hir["jump"] if h[4] == b.owner and h[-1] == "break"]
    if not jumps:
        return
    for n in b.kind["DropSite"]:
        e = b.events[n]
        l = e["place"]["local"]
        if (e["replace"] or e["absent"] or b.rows[n]["rule"] or b.reasons[n] or b.v[l]["ty"] != STRING
                or not (end := destruction(b, n)) or not (exit_ := only(route(b, n, jumps)))
                or exit_ != only(route(b, end[0], jumps))):
            continue
        jp, loop, br = exit_
        w = only(b.defs[l])
        if (w is None or b.events[w]["place"] != e["place"] or b.events[w]["k"] != "CallResult"
                or b.events[w]["type"] != STRING or not b.reaches(w, n) or not b.reaches(w, br)
                or not checked(b, b.events[w]["at"][0]) or not checked(b, b.events[br]["at"][0])
                or not loop[0] < b.site(w)["callsite"][0] < b.site(w)["callsite"][1] < jp[0]
                or not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                            and h[:2] == tuple(b.site(w)["callsite"]) and h[10:12] == tuple(b.v[l]["source"]["span"]))
                or b.d.hir["exits"].count(jp[:4] + loop[:4]) != 1 or b.site(n)["span"][1] != loop[1]
                or only(b.defs[b.events[br]["place"]["local"]]) != br):
            continue
        cases = outcomes(b, e["at"][0])
        check = equal if b.events[br]["k"] == "Assignment" else length
        proof = check(b, n, jp, loop, w, br, cases)
        if proof:
            head, lane, via = proof
            hit = only(receipt(b, n, jp, head, lane, via))
            if hit:
                b.record([n, *end], [hit], "whole String dropped along the selected break",
                         via=[w, br, *via], rows={jp[2]: "break writes the loop result before this exit"})
