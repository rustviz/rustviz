"""A no-argument closure hands its owned result to a named parameter.

The two closure targets show the borrow, its end and the transfer, in
that order. The separate glyph connects the closure column to the
outer call token. Require both normal calls and the precise operand.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_question_statements import closure
from rv3_observe import only
from rv3_results import parameter
from rv3_transfers import noncopy


def consumer(b, m, j):
    i = m.result
    q, read = b.events[i], b.events[j]
    c = call(b, j)
    pos = read["ordinal"]
    if (not ordinary(b, c) or c.block.get("method") or c.written[-1] != "call"
            or not pos or c.args.get(pos) != j or not c.written_position(pos)
            or c.block["arguments"][pos - 1] != m.site or read["op"] != "Call"
            or b.site(j) != c.site or q["successor"] != [read["at"][0], 0]
            or b.pred.get(tuple(q["successor"])) != {tuple(q["at"])}
            or b.definition(j) != i or not path_to(b, i, j)
            or read["place"] != q["place"] or read["fields"] or q["fields"]
            or not noncopy(read) or q["type"] != read["type"]):
        return
    name = parameter(c, pos)
    if (not name or only(p for p in range(1, c.written[-2] + 1) if parameter(c, p) == name) != pos):
        return
    dest = only(raw for raw in b.d.bodies.values() if raw["name"] == c.block["callee"])
    formal = dest["vars"][pos]
    key = only(x for x in formal["names"] if x["name"] == name)
    slot = b.v[q["place"]["local"]]
    if (key and key["place"] == dict(local=pos, projection=[]) and formal["ty"] == slot["ty"] == q["type"]
            and not formal["copy_type"] and not slot["copy_type"] and not slot["ref"]
            and slot["source"] == m.site and b.scratch(q["place"]["local"])):
        return c, name


def reading(b, m, c, dest, j):
    proof = only(closure(b, c, m))
    if not proof:
        return
    dot, trigger, _, via = proof
    label = m.target()
    mark = dot.m
    key = mark.binding
    d = b.d
    if (not key or key.name != label or key.body != b.body or key.local != b.events[via[0]]["place"]["local"]
            or not b.v[key.local]["ty"].startswith("{closure@")
            or not resolved_use(b, key.local, list(m.written[6:8]), True)
            or not {(key.start, key.stop), m.written[6:8]} <= d.tokens.get(mark.handle, set())
            or not all(on_site(b, n, mark) for n in (m.result, j, via[-1]))):
        return
    fn = only(t.m for t in b.lines[mark.line] if t.m.role == "fn" and t.m.endpoints == mark.endpoints
              and t.m.symbols == (label, c.target()) and t.m.words == [label, label]
              and not t.m.binding and not t.m.column and not t.m.lane and t.m.end == mark.line
              and c.written[6:8] in d.tokens.get(t.m.handle, ()))
    if not fn:
        return
    for app, handle in [(m.written, mark.handle), (c.written, fn.handle)]:
        if only(h for h in d.hir["application"] if h[4] == b.owner and h[8] == mark.line
                and h[6:8] in d.tokens[handle]) != app:
            return
    goal = f"{dest} in {c.target()}."
    expected = [[("", f"The call takes an immutable reference to the closure in {label}."),
                 ("", f"The immutable borrow of {label} ends when {label} returns."),
                 ("", f"The result of {label} moves to {goal}")],
                [("", f"{label} borrowed for the call (immutable)."),
                 ("", f"The immutable borrow of {label} ends on return from {label}."),
                 ("", f"Move from {label}’s result to {goal}")]]
    if dot.words == trigger.words == expected:
        return [(t.target, [2, 1], [2, 1]) for t in (dot, trigger)], [*via, c.result]


def closure_results(b):
    for i in b.kind["CallResult"]:
        if b.events[i].get("callable") != "Fn":
            continue
        m = call(b, i)
        if (not m or not m.written or m.written[-2:] != (0, "call") or m.site["macros"]
                or m.site["span"] != m.site["callsite"] or m.block["call_source"] != "Normal"):
            continue
        j = sole(b, i, {"Move"})
        if j is None or not (pair := consumer(b, m, j)):
            continue
        if evidence := reading(b, m, *pair, j):
            citations, via = evidence
            record(b, [i, j], citations, "closure result moved into a named argument", via)
