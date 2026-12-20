"""Independent operand and axis checks for conditional destruction at a pair of ?s."""
import re

from rv3_calls import call
from rv3_contact import resolved_use
from rv3_link_try import operator, read_into
from rv3_observe import only
from rv3_question_paths import decode, spelling
from rv3_transfers import using


def visible_slot(b, m, label):
    key = m.binding
    return (key and m.role == "dot" and m.hit and m.symbols[1] == ""
            and m.symbols[0].partition("@")[0] == key.name == m.column == label
            and b.d.columns.get(m.handle) == label
            and (key.start, key.stop) in b.d.tokens.get(m.handle, ()))


def direct_use(b, l, site):
    """The raw use, HIR resolution and MIR debug binding have to agree."""
    span = site["span"]
    if (span != site["callsite"] or site["macros"] or site["lowering"]
            or not resolved_use(b, l, span, True)):
        return
    t = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == span)
    if not t or t[-1] != b.root(l) or b.d.source[slice(*span)].decode() != t[-1]:
        return
    return only(h for h in b.d.hir["definition"]
                if h[4] == b.owner and h[:2] == t[5:7] and h[-1] == t[-1])


def checked_residual(b, dep, trail):
    """Trace the actual Try::branch argument through its unique Use
    to the exact input, including whether it moved or was copied.
    """
    if not trail or not dep.residual:
        return
    via, cases = trail
    test = decode(b, cases[-1])
    if (not test or test.success or test.span != dep.span or test.row != dep.line
            or not spelling(b, test)):
        return
    start, stop = dep.span
    data = operator(b, test.call)
    if not data:
        return
    branch, arg, maker = data
    n = using(b, maker)
    if n is None or not read_into(b, maker, n):
        return
    operand = b.events[n]
    l = operand["place"]["local"]
    if (not b.v[l]["arg"] or b.v[l]["guard_ref"] or operand["place"]["projection"]
            or operand["fields"] or b.events[arg]["place"]["projection"]
            or not b.scratch(b.events[arg]["place"]["local"])
            or b.site(n) != branch.block["arguments"][0]
            or b.site(n)["span"] != [start, stop - 1] or not direct_use(b, l, b.site(n))
            or spelling(b, test) != b.root(l) + "?"):
        return
    returned = call(b, via[0])
    if (not returned or returned.result != via[0] or set(returned.args) != {1}
            or returned.block["arguments"][0]["callsite"] != [stop - 1, stop]
            or tuple(returned.site["span"]) != dep.span
            or "Desugaring(QuestionMark)" not in returned.site["lowering"]):
        return
    sent = b.events[returned.args[1]]
    if sent["k"] != "Move" or not sent["move_out"] or sent["fields"] or sent["place"]["projection"]:
        return
    return test


def whole_runtime(b, r, graph):
    q = b.events[r]
    node = graph.get(q["runtime"][0])
    return (node and node["op"] == "drop" and not node["cleanup"] and node["at"] == q["at"]
            and not node["box"] and not node["dispatch"]
            and q["runtime"] == [node["bb"], 0] and not q["fields"])


def complete(t, hits):
    """An extra or contradictory drop claim on this dot is not part
    of the identified receipts. Reject it even in just one style.
    """
    for style, seq in enumerate(t.words):
        selected = {j for hit in hits if hit[0] == t.target
                    for start, size in [hit[1 + style]] for j in range(start, start + size)}
        for j, (head, text) in enumerate(seq):
            if j not in selected and re.search(r"\b(drops|dropped|dropping|drop flag)\b", text, re.I):
                return False
    return True


def named_returns(b, i, deps, t, label):
    """On the first failure the owner survives. Its later move must
    resolve to that same binding. Check both questions, even when the
    other outcome has no drop clause because the local is empty.
    """
    from rv3_link_o_returnflags import departure
    if len(deps) != 2 or not visible_slot(b, t.m, label):
        return
    if any(not dep or not dep.residual or dep.line != t.m.line for dep in deps):
        return
    left, right = sorted(deps, key=lambda d: d.span)
    if (sorted(h[:2] for h in b.d.hir["question"] if h[4] == b.owner and h[2] == left.line)
            != [left.span, right.span] or left.span[1] > right.span[0]):
        return
    first = checked_residual(b, left, departure(b, left))
    second = checked_residual(b, right, departure(b, right))
    if not first or not second or first.call == second.call:
        return
    l = b.events[i]["place"]["local"]
    n = only(j for j in b.kind["Move"] if b.events[j]["place"]["local"] == l
             and not b.blocks[b.events[j]["at"][0]]["cleanup"])
    if n is None:
        return
    use = b.events[n]
    if (use["op"] != "Use" or use["place"] != b.events[i]["place"]
            or use["copy_type"] or not use["move_out"] or use["fields"]
            or not direct_use(b, l, b.site(n))):
        return
    writer = only(b.peers(use["at"], "Assignment"))
    if writer is None or not read_into(b, writer, n):
        return
    return first
