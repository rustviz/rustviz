"""Transfers into a closure as it is built in the enclosing body.

The hidden receiver's debug field identifies the outer binding. Check
that field, its actual input and (for a reference) its precise loan
before looking for the caption. A call inside the closure is a separate
event, even if it is printed on the same dot.
"""
from rv3_borrows import erased, mut_required
from rv3_captures import closure_at, field_binding, forwarded
from rv3_contact import anchors, column, on_site, qualifier, ref_kind
from rv3_link_captured import capture
from rv3_link_disjoint import consequence_at_parent, disjoint, source
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_transfers import consequence, noncopy


def creation(b, i):
    e = b.events[i]
    child = b.d.bodies.get(closure_at(e))
    k = e["place"]["local"]
    site = b.site(i)
    if (not child or child["kind"] != "Closure" or e["op"] != "Aggregate"
            or e["place"]["projection"] or only(b.defs[k]) != i or site["macros"]
            or site["span"] != site["callsite"] or e["fields"] or e["unsize_slice"]):
        return
    recv = child["vars"][1]
    prefix = ("&" if recv["immutable_ref"] else "&mut ") if recv["ref"] else ""
    x, y = site["span"]
    fields = inputs(b, i)
    if (not fields or len(fields) != e["aggregate"]["arity"]
            or not only(h for h in b.d.hir["closure"] if h[:2] == (x, y))
            or not x == child["source"]["span"][0] < child["source"]["span"][1] <= y
            or b.v[k]["ty"] != erased(e["type"]) or recv["ty"] != prefix + b.v[k]["ty"]):
        return
    return child, fields


def selected(b, i, child, pos, n):
    key = field_binding(b.d, child, pos, b.body)
    if not key or b.site(n) != b.site(i) or b.events[n]["fields"]:
        return
    binding = key[0]
    x, y = b.site(n)["span"]
    if (not any(h[4] == b.owner and h[-1] == binding.name and x <= h[0] < h[1] <= y
                and h[5:7] == (binding.start, binding.stop) for h in b.d.hir["use"])
            or b.v[binding.local]["guard_ref"]):
        return
    field = capture(b, i, n, key, creation=True)
    if not field:
        return
    if not field.by_ref:
        e = b.events[n]
        if noncopy(e) or e["k"] == "Copy" and e["copy_type"] and not e["move_out"]:
            return field, [n]
        return
    a = b.definition(n)
    issue = only(b.peers(b.events[a]["at"], "Borrow"))
    if (issue is None or b.events[issue]["store"] != b.events[n]["place"]
            or b.v[b.events[n]["place"]["local"]]["copy_type"] != field.immutable
            or b.site(issue) != b.site(i) or b.events[n]["k"] != "Move"
            or b.events[issue]["kind"] not in (
                "Shared", "Mut { kind: Default }", "Mut { kind: ClosureCapture }")):
        return
    return field, [issue, a, n]


def destination(b, i):
    k = b.events[i]["place"]["local"]
    if b.root(k):
        return k, None, []
    route = forwarded(b, i)
    if not route:
        return
    c, j = route
    sent = b.events[j]
    # The body itself can span several rows. Require the written
    # argument and call token on the row where the closure starts.
    row = written_row(b, i)
    if (not c.written_position(sent["ordinal"]) or c.site["macros"]
            or list(c.written[:2]) != c.site["span"] or c.site["span"] != c.site["callsite"]
            or c.written[8:10] != (row, row) or c.argument(sent["ordinal"] - 1)[2] != row
            or written_row(b, j) != row or written_row(b, c.result) != row
            or not path_to(b, i, j) or sent["place"] != b.events[i]["place"]
            or sent["type"] != b.events[i]["type"] or sent["k"] != "Move" or not sent["move_out"]
            or sent["copy_type"] != b.v[k]["copy_type"] or not b.scratch(k)
            or only(a for a in b.d.hir["application"]
                    if a[8] == row and b.d.source[a[6]:a[7]].decode().split("::")[-1] == c.function)
            != c.written):
        return
    # These captions do not number closure arguments. Do not
    # choose between two closure expressions in the same call.
    if only(h for h in b.d.hir["closure"]
            if c.written[0] < h[0] < h[1] < c.written[1] and h[2] == row) is None:
        return
    return None, c, [i, j]


def arrow(b, f, dest, c, part):
    l = f.binding.local
    for t in b.overlays[0, l]:
        m = t.m
        src = source(b, f, part, m, 0) if part is not None else column(b, l, m, 0)
        if (not src or m.role != "arrow" or m.end != m.line or not on_site(b, f.operand, m)
                or b.binding(m, m.endpoints[0]) != f.binding
                or part is None and m.symbols[0].split("@")[0] != src):
            continue
        if c:
            if m.endpoints[1] is None and m.symbols[1] == c.target() and on_site(b, c.result, m):
                yield t, src, None
        else:
            k = b.binding(m, m.endpoints[1])
            name = column(b, dest, m, 1)
            if (k and name and m.symbols[1].split("@")[0] == name
                    and b.d.by_definition.get((b.body, k.start, k.stop)) == k):
                yield t, src, name


def by_value(b, f, dest, c, part=None):
    n = f.operand
    copied = b.events[n]["k"] == "Copy"
    for t, src, name in arrow(b, f, dest, c, part):
        kind = ref_kind(b.v[f.binding.local])
        if part is not None:
            kind = "mutable" if f.ty.startswith("&mut ") else "immutable" if f.ty.startswith("&") else None
        action = "[Cc]opy" if copied else "[Mm]ove"
        label = "the " + kind + " reference in " if kind else ""
        for fn in c.names() if c else [None]:
            target = "the closure passed to " + fn if fn else "the closure in " + name
            if c and c.block["callee"] == "std::thread::spawn":
                if fn != "spawn":
                    continue
                target += ", which requires a 'static closure"
            tail = src + " to " + target + "."
            hit = t.match(action + quote(" from " + label + tail), action + quote(" from " + tail),
                          context=qualifier(b, n))
            cue = agreement(t, hit)
            if cue is None or cue == "On this path, " and not t.m.lane:
                continue
            if copied:
                yield [hit]
                continue
            loss = consequence(b, n, src, target, written_row(b, n))
            if not loss:
                continue
            dot = b.by_target[loss[0]]
            same = (dot.m.handle == t.m.endpoints[0] if part is None
                    else consequence_at_parent(b, f, dot, loss, src))
            if (dot.m.binding == f.binding and same
                    and on_site(b, n, dot.m) and agreement(dot, loss) == cue):
                yield [hit, loss]


def by_reference(b, f, issue, dest, c, part=None):
    n = f.operand
    special = b.events[issue]["kind"] == "Mut { kind: ClosureCapture }"
    if c:
        dots = (anchors(b, f.binding.local) if part is None else
                ((t, src) for t in b.participants[f.binding.local]
                 if t.m.role == "dot" and (src := source(b, f, part, t.m))))
        choices = ((t, name, None) for t, name in dots
                   if t.m.binding == f.binding and t.m.endpoints == (t.m.handle, None)
                   and t.m.line == t.m.end and on_site(b, n, t.m) and on_site(b, c.result, t.m))
    else:
        choices = arrow(b, f, dest, c, part)
    for t, src, name in choices:
        what = ("*" if f.through else "") + src
        ctx = qualifier(b, issue)
        delivered = True
        if special and (not c or f.through or part is not None):
            if c and only(h for h in b.d.hir["closure"] if h[2] == t.m.line) is None:
                continue
            hit = t.match("[Tt]he closure takes a unique borrow of " + quote(what + "."),
                          "[Tt]he closure borrows " + quote(what + " uniquely."), context=ctx)
            delivered = False
        elif c:
            mode = " with a unique immutable borrow" if special else " immutably" if f.immutable else " mutably"
            req = not (f.immutable or special) and mut_required(b, t.m, b.events[issue]["place"])
            tail = " (requires mut on " + src + ")." if req else "."
            names = set(c.names())
            if c.block["callee"].endswith("::" + c.target()):
                names.add(c.block["callee"])
            hit = only(h for fn in names if (h := t.match(
                "[Tt]" + quote("he closure borrows " + what + mode + " and is passed to " + fn + tail),
                quote(fn + " receives a closure that borrows " + what + mode + tail), context=ctx)))
        else:
            mode = "an immutable" if f.immutable else "a mutable"
            tail = name + " captures " + mode + " reference to " + what + "."
            hit = t.match("[Tt]he closure in " + quote(tail), quote(tail), context=ctx)
        cue = agreement(t, hit)
        if cue is not None and (cue != "On this path, " or t.m.lane):
            # Taking a unique borrow does not itself say the closure
            # was passed to a particular call.
            yield [hit], delivered


def environments(b):
    for i in b.kind["Assignment"]:
        if not (made := creation(b, i)) or not (route := destination(b, i)):
            continue
        dest, c, passed = route
        child, fields = made
        for pos, n in fields.items():
            if b.rows[n]["rule"] or b.reasons[n]:
                continue
            if proof := selected(b, i, child, pos, n):
                f, steps = proof
                part = None
            elif proof := disjoint(b, i, child, pos, n):
                f, steps = proof
                part = steps[0]
            else:
                continue
            if f.by_ref:
                found = only(by_reference(b, f, steps[0], dest, c, part))
                if not found:
                    continue
                hits, delivered = found
            else:
                hits = only(by_value(b, f, dest, c, part))
                if not hits:
                    continue
                delivered = True
            if delivered:
                steps += passed
            claim = [q for q in steps if not b.rows[q]["rule"] and not b.reasons[q]]
            sequence = dict.fromkeys([i, *steps] + ([c.result] if c else []))
            via = [q for q in sequence if q not in claim]
            effect = "closure field captured by " if part is None else "disjoint field captured by "
            b.record(claim, hits, effect + ("reference" if f.by_ref else "value"), via=via)
