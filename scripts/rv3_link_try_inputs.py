"""Question marks on dereferenced places and nonstandard early returns."""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import access_name, anchors, column, on_site, qualifier, ref_kind, resolved_use
from rv3_departures import routes
from rv3_inventory import loc
from rv3_link_initializers import destination
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_success import forward, origin, wording
from rv3_link_try import OPTION, RESULT, alternatives, extraction, operator, read_into
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path
from rv3_patterns import record_residual
from rv3_transfers import using


def dereferenced(b, c, i, n):
    """Only explicit dereferences of a resolved name, with no adjustment."""
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    depth = len(p["projection"])
    if (not depth or p["projection"] != ["deref"] * depth or e["fields"]
            or not b.root(l) or v["guard_ref"] or not read_into(b, i, n)
            or b.site(i) != b.site(n) or b.site(i)["span"] != b.site(i)["callsite"]):
        return
    ty = erased(e["type"])
    if v["immutable_ref"]:
        if depth != 1 or v["ty"] != "&" + ty or not e["copy_type"]:
            return
    elif v["ty"] != "std::boxed::Box<" * depth + ty + ">" * depth:
        return
    a, z = b.site(n)["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z)
    if (not use or not resolved_use(b, l, list(use[:2]), True)
            or a != c.site["span"][0] or z + 1 != c.site["span"][1]
            or b.d.source[z:z+1] != b"?" or b.d.source[a:use[0]].strip() != b"(" + b"*" * depth
            or b.d.source[use[1]:z].strip() != b")"):
        return
    if any(k != n and b.events[k]["k"] in READS and b.events[k]["place"] == p
           and b.site(k)["line"] == b.site(n)["line"] for k in b.users[l]):
        return
    for t, name in anchors(b, l):
        m = t.m
        src = "*" * depth + name
        if (m.endpoints != (m.handle, None) or m.line != m.end
                or not on_site(b, n, m) or not on_site(b, c.result, m)
                or (m.binding.start, m.binding.stop, m.binding.name) != (*use[5:7], use[-1])
                or access_name(b, n, m) != src):
            continue
        if e["copy_type"]:
            action = t.match("[Tt]his copies the value in " + quote(src + "."),
                             "[Cc]opy from " + quote(src + "."), context=qualifier(b, n))
            value = "a copy of " + src
        else:
            moved = "[Mm]ove from " + quote(src + ".")
            action = t.match(moved, moved, context=qualifier(b, n))
            value = "the value moved from " + src
        head = agreement(t, action)
        put = t.match("[Tt]he " + quote("? operator receives " + value + "."),
                      "[Pp]ass " + quote(value + " to the ? operator."), context=qualifier(b, i))
        if head not in (None, "On this path, ") and agreement(t, put) == head:
            yield t, [action, put]


def leaves(b, c, ret, m):
    """Bind a return to the question mark in this very function or closure."""
    at = tuple(b.events[ret]["at"])
    routes_here = routes(b.d, b.raw)
    if at not in routes_here.sources:
        return False
    departure = routes_here.sources[at]
    span = tuple(c.site["span"])
    if b.body == b.owner:
        return (departure and departure.residual and departure.span == span
                and departure.line == m.line)
    # A closure has its own MIR body but shares the enclosing HIR
    # owner. Resolve the actual AggregateKind::Closure by DefId.
    key = b.binding(m, m.endpoints[1]) if m.role == "fn" else m.binding
    if (b.raw["kind"] != "Closure" or not key or key.body != b.body
            or b.raw["source"]["macros"] or c.site["line"] != m.line):
        return False
    parent = b.d.bodies[b.owner]
    built = only(e for e in parent["events"] if e["k"] == "Assignment" and e["op"] == "Aggregate"
                 and e["aggregate"] and e["aggregate"]["kind"] == "closure"
                 and e["aggregate"].get("owner") == b.body)
    if not built:
        return False
    site = parent["sites"][loc(built["at"])]
    body = only(h for h in b.d.hir["body"] if h[4] == b.body)
    closure = only(h for h in b.d.hir["closure"] if list(h[:2]) == site["span"])
    if (not body or not closure or site["macros"] or site["callsite"] != site["span"]
            or closure[0] != b.raw["source"]["span"][0] or closure[1] != body[1]
            or not closure[0] < body[0] <= span[0] < span[1] <= body[1]):
        return False
    return not any(h[4] != b.body and body[0] <= h[0] <= span[0] < span[1] <= h[1] <= body[1]
                   for h in b.d.hir["body"])


def exit_receipt(b, c, n, t):
    """A Try implementation need not be Option or Result.

    A generic failure receipt makes no claim about which variant is
    returned. Require a single question on this row in that case.
    """
    ty = erased(b.events[c.args[1]]["type"])
    if ty.startswith((OPTION, RESULT)):
        if ty.startswith(OPTION):
            tag, condition, value, head = "None", "If the option is None, ", "None", OPTION
        else:
            tag, condition, value, head = "Err", "If the result is Err, ", "an error", RESULT
        if not b.v[0]["ty"].startswith(head) or not erased(b.events[n]["type"]).startswith(head):
            return

        def typed(m, seq, j, size):
            label = seq[j][0]
            return label == condition or (("? fails" in label or "next fails" in label
                                            or "another fails" in label or "? takes the early exit" in label)
                                           and check_path(b, n, m, label))

        return t.match(quote("? returns " + value + " to the caller."),
                       quote("? returns " + tag + "."), context=typed)

    if only(q for q in b.d.hir["question"] if q[4] == b.owner
            and q[2] <= t.m.line <= q[3]) != (*c.site["span"], t.m.line, t.m.line, b.owner):
        return

    def failed(m, seq, j, size):
        return seq[j][0] == "On the failure branch, "

    return t.match(quote("? produces the return value and exits early."),
                   quote("? returns early."), context=failed)


def early(b, c, arm, t, refs, via):
    """Trace the Break payload through both private stores into FromResidual."""
    i, n = arm
    if b.reasons[n] or not on_site(b, n, t.m):
        return
    exit_to = exit_receipt(b, c, n, t)
    if not agreement(t, exit_to):
        return
    p = b.events[i]["place"]
    r = only(x for x in b.users[p["local"]] if b.events[x]["k"] in READS | LEND)
    if (r is None or b.events[r]["place"] != p or not b.reaches(i, r) or not path_to(b, i, r)
            or b.events[r]["k"] != b.events[n]["k"] or b.events[r]["type"] != b.events[n]["type"]):
        return
    put = only(x for x in b.peers(b.events[r]["at"], "Assignment") if using(b, x) == r)
    if put is None or not read_into(b, put, r) or b.site(put) != b.site(n):
        return
    read = sole(b, put, {"Move"})
    if read is None or not path_to(b, put, read):
        return
    e = b.events[read]
    end = call(b, read)
    if (not e["move_out"] or e["place"] != b.events[put]["place"]
            or e["copy_type"] != b.events[n]["copy_type"] or e["type"] != b.events[n]["type"]
            or not end or end.args != {1: read} or end.site != c.site or end.block["arguments"] != [b.site(n)]
            or end.block.get("lang") != "FromResidual"
            or end.block["callee"] != "std::ops::FromResidual::from_residual"
            or not on_site(b, end.result, t.m)):
        return
    result = b.events[end.result]
    if (result["place"] == dict(local=0, projection=[]) and erased(result["type"]) == b.v[0]["ty"]
            and leaves(b, c, end.result, t.m)):
        record_residual(b, n, [i, r, put, read, end.result], [*refs, exit_to],
                        "failure payload converted into early return", via)


def glyph(b, data, arms):
    """A function glyph, its arrow and its named success destination.

    The glyph can have no highlighted code token. Its endpoint must
    then identify the binding for this whole initializer, and its
    arrow and destination must both say what arrived on success.
    """
    c, arg, i = data
    positive, _, test = arms
    inner = call(b, i)
    chain = forward(b, c, positive)
    if not chain or not ordinary(b, inner) or inner.result != i:
        return
    r, put = chain
    l = b.events[put]["place"]["local"]
    pat = b.v[l].get("pattern")
    if (not b.root(l) or not pat or not b.v[l]["user"] or b.v[l]["guard_ref"]
            or pat["macros"] or inner.written[0] != c.site["span"][0]
            or inner.written[1] + 1 != c.site["span"][1]
            or inner.written[-1] == "method" and not inner.block.get("method")):
        return
    for slot, actual in enumerate(inner.block["arguments"]):
        h = inner.argument(slot)
        if not h or list(h[:2]) != actual["span"] or actual["macros"]:
            return
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and list(h[10:12]) == pat["span"] and list(h[:2]) == c.site["span"])
    if not decl or decl[9] != c.site["line"]:
        return
    kind = ref_kind(b.v[l])
    copied = b.events[r]["copy_type"]
    if kind:
        what = "the " + kind + " reference " + ("copied" if copied else "moved")
        detail = "the " + kind + " reference in "
    elif copied:
        what, detail = "a copy", ""
    else:
        return
    fn = inner.target()
    action = "[Cc]opy" if copied else "[Mm]ove"
    verb, short = ("goes", "[Tt]ransfer") if b.events[arg]["copy_type"] else ("moves", "[Mm]ove")
    preposition = " of " if b.events[arg]["copy_type"] else " from "
    for dot, dst in anchors(b, l):
        if not destination(b, l, dot, decl) or not on_site(b, put, dot.m):
            continue
        tail = what + " from the success payload of ?."
        take = dot.match(quote(dst + " now holds " + tail), quote(dst + " gets " + tail),
                         context=qualifier(b, put))
        cue = wording(b, put, test[1], dot, take)
        if not cue:
            continue

        def endpoint(t):
            m = t.m
            return (m.endpoints == (None, dot.m.handle) and m.symbols[0] == fn
                    and m.symbols[1].partition("@")[0] == dst and m.line == m.end == dot.m.line
                    and m.lane == dot.m.lane and column(b, l, m, 1) == dst
                    and on_site(b, i, m) and on_site(b, r, m))

        line = b.lines[dot.m.line]
        t = only(x for x in line if x.m.role == "fn" and endpoint(x))
        arrow = only(x for x in line if x.m.role == "arrow" and endpoint(x))
        if not t or not arrow:
            continue
        value = "the success value from ? to " + dst + "."
        send = arrow.match(action + quote(" from " + detail + value), action + quote(" from " + value),
                           context=qualifier(b, r))
        result = t.match("[Tt]he result of " + quote(fn + " " + verb + " to the ? operator."),
                         short + quote(preposition + fn + "’s result to the ? operator."), context=qualifier(b, i))
        if (wording(b, r, test[1], arrow, send) == cue
                and agreement(t, result) not in (None, "On this path, ")):
            yield t, [result, send, take], [*positive, r, put]


def questions(b):
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch":
            continue
        data = operator(b, j)
        if not data:
            continue
        c, arg, i = data
        arms = alternatives(b, c)
        if not arms or not path_to(b, i, arg):
            continue
        positive, negative, test = arms
        n = using(b, i)
        if n is not None and b.events[n]["place"]["projection"]:
            for t, refs in dereferenced(b, c, i, n):
                b.record([n, i, arg], refs, "dereferenced argument of question mark", via=[j])
                via = [n, i, arg, j, *test]
                store, read = positive
                if not b.reasons[read] and on_site(b, read, t.m):
                    hit = extraction(b, positive, t)
                    if wording(b, read, test[1], t, hit):
                        b.record([read, store], [*refs, hit], "success payload at dereferenced input", via=via)
                early(b, c, negative, t, refs, via)
                break
        else:
            for t, refs, steps in origin(b, c, arg, i):
                via = [*steps, i, arg, j, *test]
                early(b, c, negative, t, refs, via)
                break
            if b.events[i]["k"] == "CallResult":
                for t, refs, steps in glyph(b, data, arms):
                    via = [j, *test, *steps]
                    if not b.reasons[i] and not b.reasons[arg]:
                        b.record([i, arg], refs, "call into question mark with success arrow", via=via)
                    early(b, c, negative, t, refs, [i, arg, *via])
                    break
