"""Operands of an overloaded minus or a product of two identical copies.

For x * x the two arrows say exactly the same thing. Neither one
identifies an ordinal. Require both independent hits and prove both
copies together, with the last use at the second operand only.
"""
from rv3_arguments import operator, sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import outcomes
from rv3_transfers import noncopy, using


def staged(b, c, pos):
    j = c.args[pos]
    i = b.definition(j)
    if i is None or b.events[i]["k"] != "Assignment":
        return
    n = using(b, i)
    if n is None:
        return
    q, w, m = (b.events[k] for k in (n, i, j))
    l = q["place"]["local"]
    slot = w["place"]["local"]
    v = b.v[l]
    site = c.block["arguments"][pos-1]
    if (not b.root(l) or q["place"]["projection"] or v["guard_ref"] or b.site(n) != b.site(i)
            or site["macros"] or not site["span"] == site["callsite"] == b.site(n)["span"]
            or b.site(n)["macros"] or b.site(n)["callsite"] != site["span"]
            or not resolved_use(b, l, site["span"], True) or b.source(n) != b.root(l)
            or w["successor"] or w["unsize_slice"] or any(x["fields"] for x in (q, w, m))
            or sole(b, i) != j or m["type"] != w["type"] or m["place"] != w["place"]
            or m["ordinal"] != pos or m["k"] != "Move" or not m["move_out"] or b.site(j) != c.site
            or m["at"][0] != q["at"][0] or m["at"][1] <= q["at"][1]
            or not erased(q["type"]) == erased(w["type"]) == v["ty"] == b.v[slot]["ty"]
            or not v["copy_type"] == q["copy_type"] == m["copy_type"] == b.v[slot]["copy_type"]
            or not v["needs_drop"] == q["repr"]["glue"] == m["repr"]["glue"] == w["repr"]["glue"]
            or v["needs_drop"] != b.v[slot]["needs_drop"]):
        return
    if v["copy_type"]:
        if (not v["arg"] or v["ty"] != "&i32" or not v["immutable_ref"] or not b.v[slot]["immutable_ref"]
                or b.defs[l] or q["k"] != "Copy" or q["move_out"] or v["needs_drop"]):
            return
        origin = only(a for a in b.kind["Parameter"] if b.events[a]["place"] == q["place"])
    else:
        if not noncopy(q) or not v["user"] or v["arg"] or not v["needs_drop"] or v["ref"]:
            return
        origin = only(b.defs[l])
    if origin is not None and b.events[origin]["place"] == q["place"] and b.reaches(origin, n):
        return l, (n, i, j), origin


def operands(b, k):
    w = b.events[k]
    symbol = {"std::ops::Neg::neg": "-", "std::ops::Mul::mul": "*"}.get(w["callee"])
    if not symbol:
        return
    c = call(b, k)
    count = 1 if symbol == "-" else 2
    if (not c or c.result != k or c.written or c.block.get("call_source") != "OverloadedOperator"
            or not c.block.get("method") or not c.block["real"] or c.block["cleanup"]
            or c.site["macros"] or c.site["span"] != c.site["callsite"] or w["unsize_slice"]
            or w["successor"][1] or b.pred.get(tuple(w["successor"])) != {tuple(w["at"])}
            or set(c.args) != set(range(1, count+1)) or w["arity"] != count
            or outcomes(b, w["at"][0])):
        return
    parts = [staged(b, c, j) for j in range(1, count+1)]
    if not all(parts):
        return
    l, first, origin = parts[0]
    last = parts[-1][1][0]
    x, y = c.site["span"]
    a, z = b.site(first[0])["span"]
    if count == 1:
        # The code viewer groups the operator and identifier in one
        # token. Resolve the operand by the compiler's narrower span.
        token = (x, y)
        if (x+1 != a or z != y or b.d.source[x:a] != b"-"
                or not only(h for h, toks in b.d.tokens.items() if token in toks and h not in b.d.columns)):
            return
    else:
        if (parts[1][0] != l or parts[1][2] != origin or not b.v[l]["immutable_ref"]
                or operator(b, c) != "*" or not x == a < z < b.site(last)["span"][0] < b.site(last)["span"][1] == y
                or b.events[first[0]]["at"] >= b.events[last]["at"]
                or not only((h, u, v) for h, toks in b.d.tokens.items() for u, v in toks
                            if z <= u < v <= b.site(last)["span"][0] and b.d.source[u:v] == b"*")):
            return
    ids = [n for _, group, _ in parts for n in group]
    via = [origin, k]
    if b.v[l]["copy_type"]:
        p = b.events[last]["place"]
        end = only(n for n in b.kind["ReferenceLastUse"] if b.events[n]["place"] == p)
        boundary = only(n for n in b.kind["CallerBoundary"] if b.events[n]["place"] == p)
        if (end is None or boundary is None or b.events[end]["also_defines"] or b.events[boundary]["imaginary"]
                or b.events[end]["at"] != b.events[last]["at"] or b.events[boundary]["at"] != b.events[last]["at"]
                or b.events[boundary]["successor"] != w["at"] or w["type"] != "i32"
                or w["place"] != dict(local=0, projection=[]) or only(b.defs[0]) != k):
            return
        via.extend([end, boundary])
    if len(set(ids)) == 3 * count:
        return c, l, ids, via, symbol


def identified(b, l, c, ids, m):
    key = m.binding
    v = b.v[l]
    if (not key or key.name != b.root(l) or not anchored(b, m) or column(b, l, m) != key.name
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or m.symbols[0].partition("@")[0] != key.name or m.symbols[1]
            or m.lane or not all(dot(b, i, m) for i in (*ids, c.result))):
        return False
    for n in ids[::3]:
        use = tuple(b.site(n)["span"])
        if (len(ids) > 3 and use not in b.d.tokens[m.handle]
                or not only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == use
                            and h[5:7] == (key.start, key.stop) and h[-1] == key.name)):
            return False
    if v["arg"]:
        if not only(h for h in b.d.hir["parameter"] if h[4:] == (b.body, 0) and h[:2] == (key.start, key.stop)):
            return False
        if b.raw["kind"] == "Closure":
            return (l == 2 and len(ids) == 3 and key.line == m.line
                    and only(h for h in b.d.hir["closure"] if h[0] < key.start < key.stop <= c.site["span"][0]
                             and c.site["span"][1] <= h[1]))
        return b.body == b.owner and l == 1 and len(ids) == 6
    return (b.body == b.owner and len(ids) == 3 and b.raw["kind"] == "Fn"
            and only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[:2] == (key.start, key.stop)
                     and h[-1] == key.name) and only(h for h in b.d.hir["editable"]
                                                   if h[:2] == (key.start, key.stop) and not h[4]))


def citations(b, c, l, ids, symbol):
    name = b.root(l)
    v = b.v[l]
    t = only(item for item in b.participants[l] if item.m.role == "dot" and identified(b, l, c, ids, item.m))
    if not t:
        return
    if v["copy_type"]:
        full = f"Copy from the immutable reference in {name} to {c.function}."
        brief = f"Copy from {name} to {c.function}."
        if symbol == "-":
            left = [f"{name} receives an immutable reference from the caller.",
                    f"The copy passed to neg is the last direct use of {name}."]
            right = [f"{name} receives an immutable reference.", f"Last direct use of {name} for neg."]
        else:
            left = [f"This is the last direct use of the reference in {name}.",
                    f"This function needs no more direct uses of the reference originally passed as {name}."]
            right = [f"Last direct use of {name}.", f"No more direct uses of the incoming reference in {name}."]
    else:
        full = brief = f"Move from {name} to neg."
        ty = v["ty"].split("::")[-1]
        left = [f"{name}’s resource has moved into neg.", f"You can’t use {name}.", f"This {ty} value isn’t Copy."]
        right = [f"{name} moved into neg.", "Unusable.", f"{name} has a non-Copy type."]
    if t.m.words != [" ".join(left), " ".join(right)]:
        return
    loss = t.match(list(map(quote, left)), list(map(quote, right)))
    arrows = [a for a in b.overlays[0, l] if a.m.role == "arrow" and a.m.line == t.m.line
              and a.m.symbols == (t.m.symbols[0], symbol)]
    if (not loss or len(arrows) != len(c.args) or len({tuple(a.m.hit) for a in arrows}) != len(arrows)
            or any(a.m.binding or a.m.column or a.m.handle or a.m.lane or a.m.endpoints != t.m.endpoints
                   or a.m.line != a.m.end or a.m.words != [full, brief] or not on_site(b, c.result, a.m)
                   or column(b, l, a.m, 0) != name for a in arrows)):
        return
    hits = [a.match(quote(full), quote(brief)) for a in arrows]
    if all(hits):
        return [loss, *hits]


def operator_inputs(b):
    for k in b.kind["CallResult"]:
        proof = operands(b, k)
        if not proof:
            continue
        c, l, ids, via, symbol = proof
        if any(b.rows[i]["rule"] or b.reasons[i] for i in ids):
            continue
        hits = citations(b, c, l, ids, symbol)
        if hits:
            b.record(ids, hits, "all operands of an overloaded operator", via=via)
