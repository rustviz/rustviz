"""Receipts for a fresh call in a nested constructor, literal or array.

Keep the column address separate from the address inside a variant.
Some("...") may be described by naming the String, but only the
matching Option<String> slot can support that description.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, field_at, resolved_use
from rv3_link_arguments import writer
from rv3_link_branch_products import record
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot
from rv3_members import assignment, conditioned
from rv3_observe import only, quote
from rv3_paths import check_path, written_row
from rv3_products import element, field_of
from rv3_receipts import binding_end, inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def replacement_slot(b, put, pos):
    """An aggregate assigned directly to an LHS has that LHS's span."""
    e = b.events[put]
    p = e["place"]
    s = e["aggregate"]
    op = written(b, put)
    if (not op or op[-1] != "assign" or s["kind"] not in ("array", "tuple")
            or p["projection"] or b.v[p["local"]]["ty"] != erased(e["type"])
            or not resolved_use(b, p["local"], list(op[6:8]), True)
            or b.site(put)["span"] != list(op[6:8]) or b.site(put)["macros"]):
        return
    h = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == op[10:12]
             and h[6:] == (s["kind"], s["arity"]))
    if not h:
        return
    members = sorted(q for q in b.d.hir["member_expr"] if q[4:6] == h[4:6])
    if (len(members) == s["arity"] and all(h[0] < q[0] < q[1] < h[1] and q[6] == idx
                                         for idx, q in enumerate(members))):
        return members[pos][:2]


def address(b, put, path, m, *, delayed=False):
    """Derive each field from the actual operand, in outer-to-inner order."""
    p = b.events[put]["place"]
    key = m.binding
    shown = column(b, p["local"], m, field=True)
    if (not key or not shown or key.body != b.body or b.d.by_definition.get(
            (b.body, key.start, key.stop)) != key or not delayed and not dot(b, put, m)):
        return
    edit = written(b, put)
    if put != path[0][0] or edit:
        base = assignment(b, put, m, None)
        if (not base or base != shown or delayed or not edit or edit[-1] != "assign"
                or not only(h for h in b.d.hir["use"] if h[4] == b.owner
                            and edit[6] <= h[0] < h[1] <= edit[7]
                            and h[5:7] == (key.start, key.stop) and h[-1] == key.name)):
            return
        prefix = None
    else:
        pat = b.v[key.local].get("pattern")
        if (p["projection"] or not pat or not only(h for h in b.d.hir["initializer"]
                if h[4] == b.owner and list(h[:2]) == b.site(put)["span"]
                and h[6:10] == b.d.decls.get(key) and list(h[10:12]) == pat["span"]
                and h[10] <= key.start < key.stop <= h[11])):
            return
        base = shown.partition(".")[0]
        prefix = ()
    valid = {base}
    literal = True
    for i, pos in path:
        e = b.events[i]
        s = e["aggregate"]
        kind = s["kind"]
        if kind == "array":
            if not e["type"].endswith(f"; {s['arity']}]"):
                return
            base = base + f"[{pos}]" if literal else element(s, pos, base)
            prefix = None
        elif kind in ("tuple", "struct"):
            field = str(pos) if kind == "tuple" else s["fields"][pos]
            if literal:
                if prefix is not None:
                    prefix += (pos,)
                    if prefix in b.d.members[key] and field_at(b.d.members[key], prefix) != field:
                        return
                base += "." + field
                valid.add(base)
            else:
                base = field_of(base, field)
        elif kind == "enum":
            literal = False
            if s["arity"] != 1:
                base = element(s, pos, base)
            else:
                base = f"the {s['name']} payload of {base}"
        else:
            return
    if shown in valid:
        return base


def spellings(b, path, name):
    yield name
    e = b.events[path[-1][0]]
    prefix = "the Some payload of "
    if (name.startswith(prefix) and e["type"] == "std::option::Option<std::string::String>"
            and e["aggregate"]["variant"] == 1 and e["aggregate"]["fields"] == ["0"]):
        yield "the String in " + name[len(prefix):]


def credited(b, t, via, ex, br):
    i = via[0]
    hit = t.match(ex, br, context=conditioned(b, i))
    if agreement(t, hit) is None:
        return
    heads = [next((p for p, _ in reversed(seq[:k+1]) if p), "")
             for seq, (k, _) in zip(t.words, hit[1:], strict=True)]
    if (heads[0] == heads[1] and (t.m.lane or heads[0] != "On this path, ")
            and all(dot(b, j, t.m) and check_path(b, j, t.m, heads[0]) for j in via)):
        return hit


def title_for(place):
    return place[0].upper() + place[1:] if place.startswith(("field ", "the ", "element ")) else place


def moved(b, i, fn, place):
    what, verb = ("a String", "owns") if b.events[i]["type"] == "std::string::String" else ("a value", "holds")
    name = quote(title_for(place))
    if place.startswith(("field ", "element ")):
        name = "[" + place[0].upper() + place[0] + "]" + quote(place[1:])
    return (name + quote(f" now {verb} {what} moved from {fn}’s result."),
            name + quote(f" gets {what} from {fn} (moved)."))


def later(b, put, path, i, n, t, goal, fn):
    m = t.m
    end = binding_end(b, put, m.binding)
    if (not end or not m.line < end or m.lane or not dot(b, i, m) or not dot(b, n, m)
            or any(not written_row(b, q) <= m.line <= end for q, _ in path)):
        return
    number = only(line for line, physical in b.d.physical.items() if physical == end)
    if not number:
        return
    for place in spellings(b, path, goal):
        x = quote(f"This provides the result of {fn} for {place}.")
        y = quote(f"The result of {fn} supplies {place}.")
        who = title_for(place)
        same = credited(b, t, [i, n], [x, quote(f"{who} receives the result of {fn} once the let ends on L{number}.")],
                        [y, quote(f"{who} gets the result of {fn} at binding (L{number}).")])
        if same:
            yield [same], place == goal, {}
            continue
        now = credited(b, t, [i, n], x, y)
        if not now or agreement(t, now):
            continue
        for u in b.participants[m.binding.local]:
            p = u.m
            if (p.role != "dot" or p.handle != m.handle or p.binding != m.binding
                    or p.line != end or p.end != end or p.lane or p.endpoints != m.endpoints
                    or p.column != m.column):
                continue
            hit = u.match(*moved(b, i, fn, place), context=conditioned(b, put))
            if agreement(u, hit) == "":
                yield [now, hit], place == goal, {end: "last row of this HIR initializer"}


def received(b, put, path, i, n):
    c = call(b, i)
    if not ordinary(b, c) or c.result != i or not noncopy(b.events[n]):
        return
    fn = c.target()
    via = [i, n, put, *(v for v, _ in path)]
    for t in b.participants[b.events[put]["place"]["local"]]:
        delayed = t.m.line != written_row(b, put)
        if (t.m.role != "dot" or not dot(b, i, t.m)
                or not (goal := address(b, put, path, t.m, delayed=delayed))):
            continue
        if delayed:
            yield from later(b, put, path, i, n, t, goal, fn)
            continue
        for place in spellings(b, path, goal):
            title = title_for(place)
            ex = [r"[Tt]" + quote(f"his provides the result of {fn} for {place}."),
                  quote(f"{title} receives the result of {fn}.")]
            br = [r"[Tt]" + quote(f"he result of {fn} supplies {place}."),
                  quote(f"Store the result of {fn} in {place}.")]
            hit = credited(b, t, via, ex, br)
            if not hit:
                hit = credited(b, t, via, *moved(b, i, fn, place))
            if hit:
                yield [hit], goal == place, {}


def variant(b, path, i, refs, explicit):
    # The full address in both receipts has to name the variant.
    # A one-field struct can itself be the entire payload. Require
    # that field and the enclosing variant in the same address.
    s = b.events[i]["aggregate"]
    if s["arity"] != 1 or not explicit:
        return
    if s["kind"] == "enum":
        return refs
    parent = b.events[path[-1][0]]["aggregate"]
    if (s["kind"] == "struct" and not s["fields"][0].isdecimal()
            and parent["kind"] == "enum" and parent["arity"] == 1
            and s["name"] == s["adt"] and s["variant"] == 0):
        return refs


def replacement(b, put, root, sent, built):
    # Require a separate receipt for the actual Option stored on
    # the LHS in addition to both clauses naming its String.
    ids, refs, explicit, rows = built
    s = b.events[root]["aggregate"]
    if (rows or explicit or s["kind"] != "enum" or s["arity"] != 1 or s["name"] != "Some"
            or b.events[root]["type"] != "std::option::Option<std::string::String>"):
        return
    t = b.by_target[refs[0][0]]
    name = assignment(b, put, t.m, None)
    if name:
        hit = credited(b, t, [root, sent, put], quote(f"{name} now holds an Option."),
                       quote(f"{name} holds an Option."))
        if hit:
            record(b, [root, sent, put], [*refs, hit], "call result in a replacement variant", ids)


def accept(b, ids, refs, reason, via, rows):
    if not rows:
        return record(b, ids, refs, reason, via)
    new = [q for q in ids if not b.rows[q]["rule"] and not b.reasons[q]]
    if new:
        support = dict.fromkeys([*via, *ids])
        b.record(new, refs, reason, via=[k for k in support if k not in new], rows=rows)
    return all(b.rows[q]["rule"] or b.reasons[q] for q in ids)


def place(b, put, path, n):
    w, pos = path[-1]
    span = member(b, w, n)
    if not span and w == put:
        span = replacement_slot(b, put, pos)
    e = b.events[n]
    if (not span or b.site(n) != b.site(w) or e["ordinal"] != pos or e["fields"]
            or not b.scratch(e["place"]["local"])):
        return
    i = writer(b, n, list(span))
    via = [put, *(v for v, _ in path)]
    if i is None or i in via:
        return
    if b.events[i]["k"] == "CallResult":
        proof = only(received(b, put, path, i, n))
        if proof and accept(b, [i, n], proof[0], "call result received inside a written product", via, proof[2]):
            return [i, n], *proof
        return
    if not b.events[i].get("aggregate"):
        return
    steps = inputs(b, i)
    if not steps:
        return
    built = [place(b, put, [*path, (i, k)], j) for k, j in steps.items()]
    if len(built) == 1 and built[0] and not b.events[i]["aggregate"]["constants"]:
        ids, refs, explicit, rows = built[0]
        hits = variant(b, path, i, refs, explicit)
        if hits and accept(b, [i, n], hits, "complete payload delivered in its enclosing variant", [*via, *ids], rows):
            return [i, n, *ids], hits, True, rows


def inner_values(b):
    if not any(t.m.role == "dot" and "result" in t.m.words[0] for t in b.target):
        return
    for put in b.kind["Assignment"]:
        w = b.events[put]
        if (not b.root(w["place"]["local"]) or b.site(put)["macros"]
                or w["unsize_slice"] or w["successor"] is not None):
            continue
        root = put
        sent = None
        if w["op"] == "Use":
            sent = using(b, put)
            op = written(b, put)
            if (sent is None or not op or op[-1] != "assign" or b.site(sent) != b.site(put)
                    or b.events[sent]["type"] != w["type"]):
                continue
            root = writer(b, sent, list(op[10:12]))
            if root is None or sole(b, root) != sent or not path_to(b, root, put):
                continue
        if not b.events[root].get("aggregate"):
            continue
        steps = inputs(b, root)
        if not steps:
            continue
        built = [place(b, put, [(root, pos)], n) for pos, n in steps.items()]
        if sent is not None and len(built) == 1 and built[0]:
            replacement(b, put, root, sent, built[0])
