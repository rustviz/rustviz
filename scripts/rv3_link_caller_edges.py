"""The direct-use boundary of an unchanged parameter on a switch edge.

A ReferenceBranch is about the current slot. A CallerBoundary is about
the caller's original argument. One statement can cite both only on the
same normal edge and while the slot still contains that argument.
"""
import re

from rv3_arguments import operator
from rv3_borrows import erased
from rv3_boundaries import edges, peer
from rv3_calls import call
from rv3_contact import anchors, resolved_use
from rv3_end_origins import placement, switch
from rv3_link_branch_ends import decision, heading, unique
from rv3_observe import READS, only, quote
from rv3_paths import check_path, written_row
from rv3_transfers import using


def target(b, n, m):
    p = b.events[n]["place"]
    l = p["local"]
    key = m.binding
    if (m.line != m.end or m.endpoints != (m.handle, None) or not key
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["parameter"] if h[4] == b.owner
                        and h[5] + 1 == l and h[0] <= key.start < key.stop <= h[1])):
        return
    return placement(b, n, m)


def predicate(b, j, read):
    """Trace the Boolean back to a written operand, operator or application."""
    w = b.events[j]
    site = b.site(j)
    span = site["span"]
    if site["macros"] or site["callsite"] != span or span != b.site(read)["span"]:
        return
    if w["op"] == "Call":
        c = call(b, j)
        if c and c.result == j and (c.written or operator(b, c) in ("==", "!=", "<", ">", "<=", ">=")):
            return [j]
    if w["op"] == "Use":
        if (w["constant"] and type(w.get("bool")) is bool and b.source(j) == str(w["bool"]).lower()
                and only(h for h in b.d.hir["literal"] if h[4] == b.owner and list(h[:2]) == span)):
            return [j]
        q = using(b, j)
        if q is None:
            return
        e = b.events[q]
        p = e["place"]
        l = p["local"]
        if (e["k"] == "Copy" and e["copy_type"] and not e["move_out"] and not p["projection"]
                and e["type"] == b.v[l]["ty"] == "bool" and resolved_use(b, l, span, True)):
            return [j, q]
    if w["op"] == "Operator":
        op = {"Gt": ">", "Lt": "<", "Ge": ">=", "Le": "<=", "Eq": "==", "Ne": "!="}
        h = only(x for x in b.d.hir["operation"] if x[4] == b.owner and list(x[:2]) == span and x[-1] == "binary")
        if h and b.d.source[h[7]:h[10]].decode().strip() == op.get(w["operator"]):
            return [j]


def option(b, j):
    w = b.events[j]
    p = w["input"]
    l = p["local"]
    v = b.v[l]
    site = b.site(j)
    if (site["macros"] or site["callsite"] != site["span"]
            or [(q["index"], q["name"], q["tag"], q["arity"]) for q in w["variants"]]
            != [(0, "None", "0", 0), (1, "Some", "1", 1)]):
        return
    if p["projection"] == []:
        ty = v["ty"]
    elif p["projection"] == ["deref"] and v["ref"]:
        ty = v["ty"].removeprefix("&").removeprefix("mut ")
    else:
        return
    if not ty.startswith("std::option::Option<"):
        return
    if b.root(l) and resolved_use(b, l, site["span"], True):
        return [j]
    writer = only(b.defs[l])
    if b.scratch(l) and writer is not None and not p["projection"] and b.reaches(writer, j):
        e = b.events[writer]
        c = call(b, writer)
        if (e["place"] == p and c and c.written and c.result == writer
                and b.site(writer) == site and erased(e["type"]) == ty):
            return [j, writer]


def number(b, n):
    """A match testing an integer input directly, with one literal and a wildcard."""
    e = b.events[n]
    block = b.blocks[e["at"][0]]
    q = only(b.peers(e["at"], READS))
    if q is None or len(block["switch"]) != 1:
        return
    read = b.events[q]
    p = read["place"]
    l = p["local"]
    label, selected = block["switch"][0]
    span = b.site(n)["span"]
    if (p != block["tested"] or p["projection"] or read["ordinal"] or read["op"] != "SwitchInt"
            or read["k"] != "Copy" or not read["copy_type"] or read["move_out"]
            or b.defs[l] or not b.v[l]["arg"] or read["type"] != b.v[l]["ty"]
            or not re.fullmatch(r"[iu](?:size|8|16|32|64|128)", read["type"])
            or not resolved_use(b, l, span, False) or b.source(n).split() != ["match", b.root(l)]
            or selected == block["otherwise"] or e["successor"][0] not in (selected, block["otherwise"])):
        return
    arms = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7] == span[0] and h[-1] == "match"]
    if (len(arms) == 2 and arms[0][5] == arms[1][5]
            and {b.d.source[h[11]:h[12]].decode() for h in arms} == {label, "_"}):
        return [q]


def path(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    arg = only(b.peers([0, 0], "Parameter", p))
    other = peer(b, n, "CallerBoundary", branch=True)
    if (p["projection"] or not b.v[l]["ref"] or not b.v[l]["arg"] or arg is None
            or any(not b.events[q]["place"]["projection"] for q in b.defs[l])
            or other is None or b.events[other].get("unused_entry") or not switch(b, n)
            or peer(b, other, "ReferenceBranch", branch=True) != n or b.site(n)["macros"]
            or any(b.events[i]["imaginary"] or b.rows[i]["rule"] or b.reasons[i] for i in (n, other))):
        return
    k = e["at"][0]
    to, pos = e["successor"]
    arms = set(edges(b, e["at"]))
    test = decision(b, k, to)
    if (pos or not b.blocks[to]["real"] or (to, pos) not in arms or len(arms) != 2
            or b.site(n)["span"] != b.site(n)["callsite"]):
        return
    if not test:
        integer = number(b, n)
        if integer:
            return other, [arg, *integer]
        return
    case, (r, j) = test
    read = b.events[r]
    if (read["k"] != "Move" or not read["move_out"] or b.definition(r) != j
            or b.v[read["place"]["local"]]["ty"] != read["type"]):
        return
    steps = predicate(b, j, r) if case[0] == "bool" else option(b, j)
    if steps:
        return other, [arg, r, *steps]


def named(b, n):
    edge = b.events[n]["successor"][0]
    context = heading(b, n)

    def test(m, seq, j, size):
        cue = seq[j][0]
        if cue.startswith("For values other than "):
            return size == 1 and check_path(b, n, m, cue, edge=edge)
        if cue == "In the else branch, ":
            # Several tests can end on a single line. A generic else
            # must not hide the more specific evidence for an inner one.
            arms = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "else"
                    and h[13] <= written_row(b, n) <= h[14]]
            if len(arms) != 1 or list(arms[0][11:13]) != b.site(n)["span"]:
                return False
        return context(m, seq, j, size)
    return test


def receipts(b, n):
    l = b.events[n]["place"]["local"]
    for t, label in anchors(b, l):
        location = target(b, n, t.m)
        if not location:
            continue
        hit = t.match(quote("no further direct use of the reference parameter " + label + " is needed."),
                      quote("no further direct use of " + label + "."), context=named(b, n))
        if hit and unique(t, hit):
            yield hit, location


def caller_edges(b):
    for n in b.kind["ReferenceBranch"]:
        steps = path(b, n)
        if not steps:
            continue
        item = only(receipts(b, n))
        if item:
            other, via = steps
            hit, location = item
            b.record([n, other], [hit], "direct use of the parameter ends on this edge",
                     via=via, rows={b.by_target[hit[0]].m.line: location})
