"""A complete move on the source dot of a private operand.

Relate the unique consumption to the written member or RHS. The loss
and private Use assignment are one instruction. For a returned pair,
require the arrow to the exact returned field for each transfer.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import anchors, column, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_copies import location, private
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_link_whole_returns import origin
from rv3_observe import READS, only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def slot(b, i):
    w = b.events[i]
    k = w["place"]["local"]
    out = b.v[k]
    block = b.blocks[w["at"][0]]
    if (w["op"] != "Use" or w["place"]["projection"] or not b.scratch(k)
            or not block["real"] or block["cleanup"] or w["aggregate"] or w["input"]):
        return
    n = using(b, i)
    j = sole(b, i, READS)
    if n is None or j is None or b.definition(j) != i:
        return
    e, r = b.events[n], b.events[j]
    l = e["place"]["local"]
    v = b.v[l]
    s = b.site(n)
    if (not noncopy(e) or not noncopy(r) or not b.root(l) or e["place"]["projection"] or r["place"] != w["place"]
            or e["fields"] or w["fields"] or r["fields"] or w["unsize_slice"] or w["successor"] is not None
            or v["copy_type"] or out["copy_type"] or v["guard_ref"] or out["guard_ref"] or v["ref"] or out["ref"]
            or not e["type"] == r["type"] == w["type"] or not erased(e["type"]) == out["ty"] == v["ty"]
            or not e["repr"] == w["repr"] == r["repr"]
            or not e["repr"]["glue"] == v["needs_drop"] == out["needs_drop"]
            or s["macros"] or s["lowering"] or s != b.site(i) or s["callsite"] != s["span"]
            or not resolved_use(b, l, s["span"], True) or not private(b, i, k, s["span"])
            or not path_to(b, i, j)
            or only(u for u in b.users[l] if b.events[u]["k"] == "Move"
                    and written_row(b, u) == written_row(b, n)) != n):
        return
    return n, j, l


def consumer(b, i, j):
    e = b.events[j]
    span = tuple(b.site(i)["span"])
    a = only(b.peers(e["at"], "Assignment"))
    if (a is None or b.site(j) != b.site(a) or b.site(a)["macros"]
            or b.site(a)["span"] != b.site(a)["callsite"] or b.events[a]["successor"] is not None):
        return
    if e["op"] == "Aggregate" and member(b, a, j) == span:
        return a, "member"
    if e["op"] == "Use" and using(b, a) == j:
        lhs = written(b, a)
        if lhs and lhs[-1] == "assign" and lhs[10:12] == span and b.events[a]["type"] == e["type"]:
            return a, "right-hand side"


def witness(b, n, l, returning):
    v = b.v[l]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == b.site(n)["span"])
    if not use or not (v["arg"] or v["user"]):
        return
    for t, name in anchors(b, l):
        m = t.m
        if (not dot(b, n, m) or not anchored(b, m) or m.symbols[0].partition("@")[0] != name
                or m.symbols[1] or m.endpoints != (m.handle, None)):
            continue
        mutable = origin(b, n, m, m.binding)
        if mutable is None or not all(t.words):
            continue
        head = t.words[0][0][0]
        if (head == "On this path, " or not location(b, n, use, m, head)
                or any(row[0][0] != head or any(s[0] for s in row[1:]) for row in t.words)):
            continue
        noun = "value" if returning or not v["needs_drop"] else "resource"
        left = [name + "’s " + noun + " has moved.", "You can’t use " + name]
        right = [name + " moved.", "Unusable"]
        left[1] += " until you assign it a new value." if mutable else "."
        right[1] += " until reassigned." if mutable else "."
        if all(len(words) == 3 for words in t.words):
            ty = v["ty"]
            if ty.startswith("(") and ty.endswith(")"):
                left.append("This tuple isn’t Copy.")
            else:
                left.append("This " + ty.partition("<")[0].split("::")[-1] + " value isn’t Copy.")
            right.append(name + " has a non-Copy type.")
        if (all(len(words) == len(left) for words in t.words)
                and (hit := t.match(list(map(quote, left)), list(map(quote, right))))):
            yield hit, m, name, head


def returned(b, a, j, n, l, m, name, head):
    w = b.events[a]
    shape = w["aggregate"]
    out = b.v[0]
    if (head or b.raw["kind"] != "Fn" or w["place"] != dict(local=0, projection=[])
            or w["successor"] is not None or w["fields"] or w["unsize_slice"] or not w["type"].startswith("(")
            or out["ref"] or out["copy_type"] or out["ty"] != erased(w["type"])
            or out["needs_drop"] != w["repr"]["glue"]
            or shape != dict(kind="tuple", arity=2, constants=[]) or only(b.defs[0]) != a):
        return
    pos = b.events[j]["ordinal"]
    if pos not in (0, 1):
        return
    field = ("first", "second")[pos]
    text = "Move from " + name + " to the " + field + " field of the return value."
    for t in b.overlays[0, l]:
        r = t.m
        if (r.role == "arrow" and r.endpoints == (m.handle, None) and not r.lane and not m.lane
                and r.line == r.end == m.line and r.symbols == (m.symbols[0], "caller")
                and column(b, l, r, 0) == name and b.binding(r, m.handle) == m.binding
                and r.words == [text, text] and on_site(b, n, r) and on_site(b, j, r)):
            hit = t.match(quote(text), quote(text))
            if hit:
                yield hit


def operand_moves(b):
    pairs = {}
    for i in b.kind["Assignment"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        route = slot(b, i)
        if not route:
            continue
        n, j, l = route
        if b.reasons[n] or b.rows[n]["rule"]:
            continue
        end = consumer(b, i, j)
        if not end:
            continue
        a, kind = end
        place = b.events[a]["place"]
        item = only(witness(b, n, l, not place["local"]))
        if not item:
            continue
        hit, m, name, head = item
        if place["local"] == 0:
            if kind == "member" and (arrow := only(returned(b, a, j, n, l, m, name, head))):
                record(b, [n, i, j], [hit, arrow], "move into one field of the returned pair", [a])
                pairs.setdefault(a, {})[j] = ([n, i, j], [hit, arrow])
            continue
        # Only the tuple-specific non-Copy receipt is additional for
        # private product members. Other types have a separate reader.
        if (kind == "member" and (place["projection"] or not b.scratch(place["local"])
                                  or not b.v[l]["ty"].startswith("(") or hit[1][1] != 3)
                or kind == "right-hand side" and not place["projection"]
                or any(t.m.role == "arrow" and t.m.line == m.line for t in b.overlays[0, l])):
            continue
        why = "move into a private product operand" if kind == "member" else "move at a projected assignment input"
        b.record([n, i], [hit], why, via=[j, a])
    for a, fields in pairs.items():
        args = inputs(b, a)
        if (args and set(args) == {0, 1} and set(args.values()) == set(fields)
                and len({b.events[ids[0]]["place"]["local"] for ids, _ in fields.values()}) == 2):
            record(b, [a], [hit for _, hits in fields.values() for hit in hits],
                   "both fields of the returned pair", [j for ids, _ in fields.values() for j in ids])
