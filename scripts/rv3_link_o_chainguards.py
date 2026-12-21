"""Two short-lived guards behind chained Option tests.

The first guard exists before either test, the second only after the
first succeeds. Each contributes one borrow of a Ref, an end at each
subsequent failing test and an end on the return from its own len call.
The names of the temporary columns alone cannot identify the guards.
"""
from collections import namedtuple
from html import unescape

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued
from rv3_calls import call
from rv3_contact import resolved_use
from rv3_link_address import reaches_call
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_deref import includes
from rv3_link_guard_methods import Adjustment
from rv3_link_index_receivers import consumer, same_loan
from rv3_link_issuance import reference
from rv3_link_o_chaincuts import operands, option
from rv3_link_o_guardloans import receiver
from rv3_link_o_tempends import checked
from rv3_link_phases import input_call, returning
from rv3_observe import only
from rv3_paths import outcomes, written_row

Guard = namedtuple("Guard", "maker local root loan result some none binding copied length end via")
STRING = "std::string::String"
PAYLOAD = f"std::option::Option<{STRING}>"
GUARD = f"std::cell::Ref<'_, {PAYLOAD}>"
CELL = f"&std::cell::RefCell<{PAYLOAD}>"
SOME = "When Rust matches Some, "
BOTH = "When both tests match Some, "
FAILED = "When matching Some then None, "


def method(b, j, callee, typ, *, adjustment=False):
    c = call(b, j)
    e = b.events[j]
    u = b.blocks[e["at"][0]]
    span = c.site["span"] if c else None
    if (not c or c.result != j or set(c.args) != {1} or not c.written or c.written[-1] != "method"
            or not u.get("method") or not checked(b, e["at"][0]) or e["at"] != u["end"]
            or u.get("call_source") != ("OverloadedOperator" if adjustment else "Normal")
            or e["callee"] != callee or u["callee"] != callee or e["arity"] != 1
            or c.target() != ("as_ref" if adjustment else c.function)
            or span != c.site["callsite"] or c.site["macros"] or c.site["lowering"]
            or e["successor"] not in u["targets"] or b.pred[tuple(e["successor"])] != {tuple(e["at"])}
            or e["place"]["projection"] or not b.scratch(e["place"]["local"])
            or not erased(e["type"]) == b.v[e["place"]["local"]]["ty"] == typ):
        return
    return c


def argument(b, c, ty, auto=True):
    m = c.args[1]
    e = b.events[m]
    a = b.definition(m)
    i = issued(b, a) if a is not None else None
    if (i is None or reference(b, i) != a or sole(b, a, {"Move"}) != m
            or b.events[a]["auto_ref"] != auto or b.events[i]["kind"] != "Shared"
            or e["fields"] or e["place"]["projection"] or not e["move_out"] or not e["copy_type"]
            or e["place"] != b.events[i]["store"] or e["type"] != b.events[a]["type"]
            or erased(e["type"]) != ty or b.site(m) != c.site or not includes(b, i, c.result)
            or not same_loan(b, b.events[i]) or not reaches_call(b, i, c)):
        return
    return i, a, m


def switch(b, j, i, part):
    body = b.events[j]
    k, offset = body["successor"]
    u = b.blocks[k]
    if offset or not checked(b, k) or len(u.get("switch", ())) != 1:
        return
    success, failure = u["switch"][0][1], u["otherwise"]
    head = decision(b, k, success)
    end = only(n for n in b.kind["LoanEnd"] if b.events[n]["at"] == u["end"]
               and b.events[n]["successor"] == [failure, 0] and edge_matches(b, i, n))
    if not head or head[0][:2] != ("variant", "Some") or end is None:
        return
    other = decision(b, k, failure)
    if not other or other[0][:2] != ("variant", "None"):
        return
    witness = option(b, end, other[0], part)
    if not witness or len(witness) != 5 or witness[:3] != [*head[1], j]:
        return
    # On the real edge the payload is copied into the tested binding.
    # The extra checked edge goes to the fallback, never to the copy.
    put, read = witness[-2:]
    copy = b.events[read]
    slot = b.events[put]["place"]
    link = b.blocks[success]
    taken = copy["at"][0]
    if (not link["checked"] or link["end"] != [success, 0] or link["targets"] != [[taken, 0]]
            or link["checked_targets"] != [[taken, 0], [failure, 0]]
            or b.pred[taken, 0] != {(success, 0)} or not checked(b, taken)
            or slot["projection"] or copy["k"] != "Copy" or copy["move_out"] or copy["fields"] != ["0"]
            or erased(copy["type"]) != "&" + STRING or not b.reaches(j, read)
            or b.v[slot["local"]]["ty"] != "&" + STRING):
        return
    return head[0], other[0], slot["local"], put, witness


def trace(b, g, part):
    guard = method(b, g, "std::cell::RefCell::<T>::borrow", GUARD)
    if not guard or not (first := argument(b, guard, CELL)):
        return
    orig, store, move = first
    p = b.events[g]["place"]
    l = p["local"]
    i = sole(b, g, {"Borrow"})
    if (i is None or not b.v[l]["needs_drop"] or not receiver(b, orig, CELL)
            or input_call(b, store, move) != guard or b.events[i]["place"] != p
            or b.events[i]["fields"] or b.events[i]["loan"] is None or b.site(i) != guard.site
            or not b.reaches(g, i) or b.events[g]["successor"] != b.events[i]["at"]):
        return
    a = reference(b, i)
    m = sole(b, a, {"Move"}) if a is not None else None
    c = call(b, m) if m is not None else None
    if (not c or not method(b, c.result, "std::ops::Deref::deref", "&" + PAYLOAD, adjustment=True)
            or argument(b, c, "&" + GUARD, False) != (i, a, m)
            or c.block["arguments"][0]["span"] != guard.site["span"]):
        return
    use = consumer(b, Adjustment(c.result, i, guard.written, False))
    if not use:
        return
    cuts, _, invoke = use
    j = invoke.result
    if (not method(b, j, "std::option::Option::<T>::as_ref", f"std::option::Option<&{STRING}>")
            or invoke.site != c.site or argument(b, invoke, "&" + PAYLOAD) != tuple(cuts)
            or not (test := switch(b, j, i, part))):
        return
    yes, no, binding, put, witness = test
    last = only(n for n in b.users[binding] if b.events[n]["k"] == "Borrow")
    if (last is None or b.events[last]["place"]["projection"] != ["deref"]
            or not resolved_use(b, binding, b.site(last)["span"], True) or not b.reaches(put, last)):
        return
    tmp = reference(b, last)
    arg = sole(b, tmp, {"Move"}) if tmp is not None else None
    length = call(b, arg) if arg is not None else None
    if (not length or not method(b, length.result, "std::string::String::len", "usize")
            or argument(b, length, "&" + STRING) != (last, tmp, arg)
            or input_call(b, tmp, arg) != length):
        return
    end = returning(b, i, length)
    if end is not None:
        via = [*first, g, i, a, m, c.result, *cuts, *witness, last, tmp, arg, length.result, end]
        return Guard(g, l, b.events[orig]["place"]["local"], i, j, yes, no, binding, put, length.result, end, via)


def cuts(b, guard, failed):
    """Account for all real, normal exits of this particular indexed loan."""
    i = guard.loan
    normal = {n for n in b.kind["LoanEnd"] if edge_matches(b, i, n) and not b.rows[n]["rule"]}
    result = [i]
    for _, _, k, target, _ in failed:
        n = only(n for n in normal if b.events[n]["at"] == b.blocks[k]["end"]
                 and b.events[n]["successor"] == [target, 0])
        if n is None:
            return
        result.append(n)
    result.append(guard.end)
    if (set(result[1:]) != normal or len(normal) != len(result) - 1 or b.rows[i]["rule"]
            or any(b.events[n]["imaginary"] or not continuous(b, i, n) for n in normal)
            or any(b.rows[n]["lane"] != "normal" for n in result)):
        return
    return tuple(result)


def caption(t, pairs):
    if not t:
        return
    long, short = [[(head, pair[style]) for head, *pair in pairs] for style in (0, 1)]
    if t.words == [long, short]:
        return t.target, [0, len(long)], [0, len(short)]


def physical(b, hits, guard, lane, candidates):
    """Cross-check both axes, the header and each visible copy on the panel."""
    d = b.d
    incoming, mark, finish = [b.by_target[h[0]].m for h in hits]
    h = mark.handle
    name = d.columns.get(h)
    header = only(t.m for t in b.target if t.m.role == "header" and t.m.handle == h)
    if (not name or not name.startswith("(temporary") or h not in d.axes or h in d.chosen
            or h in d.temp_bindings or d.declared.get(h) or (b.body, guard.local) in d.iterators
            or d.temp_options.get(h) != candidates or not header or not header.hit
            or header.binding or header.endpoints != (h, None) or header.symbols != (name, "")
            or header.column != name or header.lane or incoming.endpoints != (None, h)
            or incoming.symbols != ("borrow", name) or incoming.handle is not None or incoming.column
            or written_row(b, guard.maker) != incoming.line or mark.line != incoming.line
            or written_row(b, guard.end) != finish.line or finish.line <= mark.line):
        return
    for m in (incoming, mark, finish):
        node = only(el for el in d.panel.iter() if el.get("data-rv-id") == m.id)
        if (not m.hit or m.lane or m.binding or b.binding(m, h) or m.line != m.end or not d.on_branch(m)
                or node is None or node.get("transform") or node.get("data-rv-kind") != m.role
                or d.physical.get(int(node.get("data-rv-line", 0))) != m.line
                or any(unescape(node.get("data-tooltip-" + k, "")) != w
                       for k, w in zip(("text", "brief"), m.words, strict=True))):
            return
        stroke = d.stroke_lanes.get(m.id, "")
        if m is incoming:
            if (m.role != "arrow" or stroke or node.get("data-rv-to") != name
                    or node.get("data-rv-from") or only(t.m for t in b.target if t.m.role == "arrow"
                                                       and t.m.endpoints[1] == h) != incoming):
                return
            continue
        if (m.role != "dot" or m.column != name or m.endpoints != (h, None) or m.symbols != (name, "")
                or m.handle != h or node.tag.rsplit("}", 1)[-1] != "circle" or node.get("data-hash") != h
                or float(node.get("cx", -1)) != d.axes[h] or float(node.get("cy", -1)) + 5 != d.baselines[m.line]
                or stroke != (lane if m is mark else "")):
            return
    return h


def receipts(b, guard, ids, earlier, branch, candidates):
    row = written_row(b, guard.loan)
    if any(written_row(b, n) != row for n in ids[:-1]):
        return
    first = "" if earlier else SOME
    subject = "This temporary" if earlier else "this temporary"
    opening = [(first, subject + " receives the value returned by borrow.",
                subject + " holds borrow’s result.")]
    which = ("When Rust matches None, ", FAILED) if earlier else (FAILED,)
    claims = [(first, "as_ref borrows borrow’s result immutably.",
               ("Immutable" if earlier else "immutable") + " borrow of borrow’s result for as_ref.")]
    claims.extend((path, "the immutable borrow of borrow’s result ends here.",
                   "the immutable borrow of borrow’s result ends.") for path in which)
    ending = [(BOTH, "the immutable borrow of borrow’s result ends when len returns.",
               "the immutable borrow of borrow’s result ends on return from len.")]
    arrow = only(t for t in b.lines[row] if t.m.role == "arrow" and caption(t, opening))
    if not arrow or not (h := arrow.m.endpoints[1]):
        return

    def point(y):
        return only(t for t in b.lines[y] if t.m.role == "dot" and t.m.handle == h)

    hits = [caption(arrow, opening), caption(point(row), claims), caption(point(written_row(b, ids[-1])), ending)]
    if all(hits) and physical(b, hits, guard, branch if earlier else "", candidates) == h:
        return hits


def paired(b):
    """There must be a single interpretation of the two same-line borrow calls."""
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "if"]
    for positive in legs:
        negative = only(h for h in b.d.hir["leg"] if h[4:6] == positive[4:6] and h[-1] == "else")
        parts = operands(b, positive[11:15])
        if (not negative or not parts or len(parts) != 2 or positive[7:15] != negative[7:15]
                or positive[7:11] not in b.d.hir["if"] or positive[6] != 0 or negative[6] != 1):
            continue
        branch = str(positive[5]) + ".0"
        if any(b.d.legs.get((b.owner, f"{h[5]}.{h[6]}")) != h[:4] + h[7:] for h in (positive, negative)):
            continue
        left, right = (only(g for g in b.kind["CallResult"] if b.events[g]["callee"] ==
                            "std::cell::RefCell::<T>::borrow" and a < b.site(g)["span"][0]
                            < b.site(g)["span"][1] < z) for a, z, *_ in parts)
        if left is None or right is None:
            continue
        a, z = trace(b, left, parts[0]), trace(b, right, parts[1])
        if not a or not z or a.local == z.local or a.root == z.root or a.binding == z.binding:
            continue
        success = [a.some, z.some]
        if (not positive[0] <= b.site(a.length)["span"][0] < b.site(a.length)["span"][1]
                < b.site(z.length)["span"][0] < b.site(z.length)["span"][1] <= positive[1]
                or b.events[a.copied]["at"][0] != b.events[right]["at"][0]
                or b.events[z.copied]["at"][0] != b.events[a.length]["at"][0]
                or b.events[a.length]["successor"] != [b.events[z.length]["at"][0], 0]
                or any(outcomes(b, b.events[j]["at"][0]) != path for g, path in ((a, []), (z, [a.some]))
                       for j in (g.maker, g.loan, g.result))
                or any(outcomes(b, b.events[g.length]["at"][0]) != success for g in (a, z))):
            continue
        first, second = cuts(b, a, [a.none, z.none]), cuts(b, z, [z.none])
        if not first or not second:
            continue
        candidates = {(b.body, g.local) for g in (a, z)}
        x = receipts(b, a, first, True, branch, candidates)
        y = receipts(b, z, second, False, branch, candidates)
        if not x or not y:
            continue
        h, k = (b.by_target[hits[1][0]].m.handle for hits in (x, y))
        if h == k or b.d.axes[h] == b.d.axes[k]:
            continue
        routes = [*a.via, *z.via, *first, *second]
        for g, ids, hits in ((a, first, x), (z, second, y)):
            via = list(dict.fromkeys([g.maker, *(j for j in routes if j not in ids)]))
            yield g.maker, ids, hits, via


def placed(b, indices, citations, via, maker):
    """Re-derive both columns without using earlier conclusions."""
    if not indices or len(citations) != 3 or len(indices) not in (3, 4):
        return False
    if [b.events[n]["k"] for n in indices] != ["Borrow"] + ["LoanEnd"] * (len(indices) - 1):
        return False
    return only(w for w in paired(b) if w == (maker, indices, citations, via)) is not None


def run(b):
    if not any("as_ref borrows borrow’s result" in t.m.words[0] for t in b.target):
        return
    for maker, ids, hits, via in paired(b):
        if not any(b.reasons[n] for n in ids):
            b.record(ids, hits, "borrow of a temporary guard through the chained tests and selected use",
                     via=via, temporary_chain=maker)
