"""A reference prepared for a field of a let initializer.

Follow a written address or a call result to one constructor operand.
The compiler can forward a reference with a second Ref or use a further
dereference to borrow a different place. Check the latter's own caption.
"""
from rv3_arguments import sole
from rv3_borrows import issued
from rv3_contact import column, on_site
from rv3_link_branch_products import condition, record
from rv3_link_call_refs import returned
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_members import position
from rv3_observe import LEND, only, quote
from rv3_receipts import aggregate_phrases, inputs


def chain(b, n):
    move = b.events[n]
    if (move["op"] != "Aggregate" or not move["move_out"] or move["fields"]
            or move["place"]["projection"]):
        return
    i = only(b.peers(move["at"], "Assignment"))
    a = b.definition(n)
    if i is None or a is None or b.events[a]["op"] != "Ref":
        return
    w = b.events[i]
    l = w["place"]["local"]
    if (not b.root(l) or b.v[l]["guard_ref"] or b.site(i) != b.site(n)
            or w["fields"] or w["unsize_slice"] or w["successor"] is not None):
        return
    s = b.events[a]
    span = member(b, i, n)
    if (not span or tuple(b.site(a)["span"]) != span or b.site(a)["macros"]
            or b.site(a)["callsite"] != list(span) or sole(b, a) != n or not path_to(b, a, n)
            or s["type"] != move["type"] or s["place"] != move["place"]
            or s["fields"] or s["unsize_slice"] or s["repr"]["glue"]):
        return
    shape = w["aggregate"]
    if (shape["kind"] == "struct" and (shape["variant"] != 0 or shape["adt"] != shape["name"])
            or shape.get("adt") == "Option" and (shape.get("name") != "Some" or shape["variant"] != 1)):
        return
    j = only(b.peers(s["at"], LEND))
    if j is None or reference(b, j) != a or b.site(j) != b.site(a):
        return
    q = b.events[j]
    share = q["kind"] == "Shared"
    h = q["place"]["local"]
    if not same_loan(b, q) or not includes(b, j, n) or share != move["copy_type"]:
        return
    if not only(v for v in b.d.hir["address"] if v[4] == b.owner and v[:2] == span):
        fn = only(b.defs[h])
        c = returned(b, fn) if fn is not None and b.events[fn]["k"] == "CallResult" else None
        if (c and c[1:] == (j, a) and c[0].written[:2] == span and b.site(fn) == b.site(j)
                and all(b.rows[x]["rule"] == "C8" for x in (j, a))):
            return i, a, j, fn, "result", ()
        return
    if b.root(h):
        if q["k"] == "Borrow" and not s["auto_ref"] and not b.v[h]["guard_ref"]:
            return i, a, j, j, "address", ()
        return
    if not b.scratch(h) or not s["auto_ref"] or q["fields"]:
        return
    u = only(b.defs[h])
    if u is None or sole(b, u, LEND) != j or b.site(u) != b.site(j) or not path_to(b, u, j):
        return
    src = issued(b, u)
    if (src is None or reference(b, src) != u or b.site(src) != b.site(u)
            or not includes(b, src, j) or not same_loan(b, b.events[src])):
        return
    first = b.events[src]
    p = first["place"]["local"]
    if (not b.root(p) or b.v[p]["guard_ref"] or first["region"] == q["region"]
            or first["kind"] != ("Shared" if share else "Mut { kind: Default }")):
        return
    if q["place"]["projection"] == ["deref", "deref"]:
        # &r with r: &T is first &&T and then adjusted to &T.
        if (share and q["loan"] is None and b.v[p]["immutable_ref"]
                and not first["place"]["projection"] and not first["fields"]
                and b.v[h]["ty"] == "&" + b.v[p]["ty"]
                and b.v[p]["ty"] == b.v[s["place"]["local"]]["ty"]):
            return i, a, j, src, "behind", (u,)
        return
    if (q["place"]["projection"] != ["deref"] or not includes(b, src, n)
            or b.v[h]["ty"] != b.v[s["place"]["local"]]["ty"]
            or any(b.rows[x]["rule"] != "C8" for x in (j, a))):
        return
    if share:
        return i, a, j, src, "address", (u,)
    if (q["k"] != "Reservation" or q["loan"] is None
            or b.raw["loans"][q["loan"]]["activate"] != move["at"]):
        return
    active = only(k for k in b.peers(move["at"], "Activation") if b.events[k]["loan"] == q["loan"])
    if (active is not None and b.events[active]["place"] == q["place"]
            and b.rows[active]["rule"] == "C8" and b.site(active) == b.site(i)):
        return i, a, j, src, "address", (u, active)


def anchored(b, m):
    """A field can have its own column. Its declaration is on the root."""
    key = m.binding
    if not key:
        return False
    root = m.column.partition(".")[0]
    h = only(h for h, label in b.d.columns.items() if label == root and b.binding(m, h) == key)
    return h is not None and (key.start, key.stop) in b.d.tokens[h]


def initializer(b, i, key):
    l = b.events[i]["place"]["local"]
    v = b.v[l]
    pat = v.get("pattern")
    if (not key or key.local != l or not pat or pat["macros"] or v["source"]["macros"]
            or not v["source"]["span"] == pat["span"] == pat["callsite"] == v["source"]["callsite"]
            or not only(q for q in b.d.hir["binding"] if q[:2] == (key.start, key.stop)
                        and q[4:6] == (key.name, "value"))
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    x, y = b.site(i)["span"]
    return only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[6:10] == b.d.decls.get(key)
                and h[10:12] == tuple(pat["span"]) and h[10] <= key.start < key.stop <= h[11]
                and h[0] <= x < y <= h[1])


def clause(t, cue, ex, br):
    """An unprefixed continuation must follow the same heading in both styles."""
    def path(m, seq, k, width):
        return (seq[k][0] in ("", cue) and next((x for x, _ in reversed(seq[:k+1]) if x), "") == cue
                and all(not x for x, _ in seq[k+1:k+width]))
    hit = t.match(ex, br, context=path)
    if agreement(t, hit) is not None:
        return hit


def delivery(b, i, t, cue, goal, giver, tail, h):
    noun = tail + " to " + giver
    label = t.m.column
    headings = [(label + " " + full, label + " " + brief)
                for full, brief, via in aggregate_phrases(b, i, inputs(b, i))
                if not via and full.startswith("now holds ") and "." not in label]
    if h[9] == t.m.line:
        ex = ("[Tt]" + quote(goal[1:]) if goal.startswith("the ") else quote(goal))
        got = clause(t, cue, ex + quote(" receives " + noun + "."),
                     "[Ss]tore " + quote(noun + " in " + goal + "."))
        if not got:
            return
        for left, right in headings:
            head = clause(t, cue, quote(left + "."), quote(right + "."))
            if head:
                return [head, got], [i]
        if label == goal:
            return [got], []
        return
    last = only(k for k, row in b.d.physical.items() if row == h[9])
    if last is None or h[9] < t.m.line:
        return
    when = " once the let ends on L%d." % last
    ex = "[Tt]his prepares " + quote(noun + " for " + goal + ".")
    br = quote(noun + " prepared for " + goal + ".")
    if label == goal:
        got = clause(t, cue, [ex, quote(label + " holds " + tail + when)],
                     [br, quote(label + " gets " + tail + when)])
        if got:
            return [got], []
    for left, right in headings:
        got = clause(t, cue, [quote(left.replace(" now holds ", " holds ") + when), ex],
                     [quote(right + when), br])
        if got:
            return [got], [i]


def lender(b, src, behind, cue, goal, tail):
    q = b.events[src]
    x, y = b.site(src)["span"]
    use = only(h[:2] for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= y)
    for t in b.participants[q["place"]["local"]]:
        if (not dot(b, src, t.m) or not anchored(b, t.m) or use not in b.d.tokens[t.m.handle]
                or not condition(b, src, t.m, cue)):
            continue
        label = subject(b, src, t.m)
        if not label:
            continue
        if behind:
            start = clause(t, cue, "[Tt]he immutable borrow of the value behind " + quote(label + " starts here."),
                           "[Tt]he value behind " + quote(label + " borrowed (immutable)."))
            if start:
                yield "*" + label, start
            continue
        what = "immutable" if q["kind"] == "Shared" else "mutable"
        start = clause(t, cue, quote(goal + " receives " + tail + " to " + label + "."),
                       quote(label + " borrowed for " + goal + " (" + what + ")."))
        if not start and (what == "immutable" or q["place"]["projection"][:1] == ["deref"]):
            start = clause(t, cue, "[Tt]he " + quote(what + " borrow of " + label + " starts here."),
                           quote(label + " borrowed (" + what + ")."))
        if not start and what == "mutable" and not q["place"]["projection"] and any(
                (a, z) == (t.m.binding.start, t.m.binding.stop) and flag
                for a, z, _, _, flag in b.d.hir["editable"]):
            start = clause(t, cue, "[Tt]he mutable borrow of " + quote(
                label + " starts here (requires mut on " + label + ")."),
                quote(label + " borrowed (mutable, requires mut on " + label + ")."))
        if start:
            yield label, start


def reborrow(b, src, cue, goal, tail, i, slot, mark):
    c, j, _ = returned(b, src)
    if only(h for h in b.d.hir["application"] if h[8] == c.written[8]
            and b.d.source[h[6]:h[7]].decode().split("::")[-1] == c.function) != c.written:
        return
    l = mark.binding.local
    for t in b.overlays[1, l]:
        m = t.m
        if (m.role != "arrow" or m.line != m.end or m.line != c.written[8] or m.lane != mark.lane
                or m.endpoints != (None, mark.handle) or m.symbols[0] != c.target()
                or column(b, l, m, 1, field=True) != goal or position(b, i, slot, m, 1) != goal
                or not all(on_site(b, q, m) and condition(b, q, m, cue) for q in (src, j, i))):
            continue
        for fn in c.names():
            result = fn + "’s result"
            hit = clause(t, cue, quote(goal + " gets " + tail + " by reborrowing " + result + "."),
                         quote(goal + " gets a reborrow of " + result + "."))
            if hit:
                yield "the target of " + result, hit


def prepared_refs(b):
    for n in b.kind["Move"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        proof = chain(b, n)
        if not proof:
            continue
        i, a, j, src, kind, via = proof
        l = b.events[i]["place"]["local"]
        tail = "an immutable reference" if b.events[j]["kind"] == "Shared" else "a mutable reference"
        slot = ((i, b.events[n]["ordinal"]),)
        for t in b.participants[l]:
            m = t.m
            if not dot(b, i, m) or not anchored(b, m):
                continue
            h = initializer(b, i, m.binding)
            goal = position(b, i, slot, m)
            if not h or not goal:
                continue
            cues = {prefix for prefix, _ in t.words[0] if prefix != "On this path, "
                    and (prefix or tuple(b.site(i)["span"]) == h[:2])
                    and condition(b, i, m, prefix) and condition(b, src, m, prefix)}
            if len(cues) != 1:
                continue
            cue, = cues
            if kind == "result":
                supplies = reborrow(b, src, cue, goal, tail, i, slot, m)
            else:
                supplies = lender(b, src, kind == "behind", cue, goal, tail)
            for label, start in supplies:
                matched = delivery(b, i, t, cue, goal, label, tail, h)
                if matched:
                    hits, ids = matched
                    if kind == "result":
                        ids.append(src)
                    record(b, [n, a, *ids], [start, *hits],
                           "reference prepared for this initializer field", [src, j, i, *via])
                    break
            if b.reasons[n]:
                break
