"""A copy at the source, before any transfer from its temporary.

The source sentence can witness the Copy and the private storage of
that same operation. The next operand, a merge or the value provided
by a jump needs its own evidence.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, resolved_use
from rv3_link_issuance import at_lender
from rv3_link_payloads import agreement
from rv3_link_replacements import replacement
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, written_row
from rv3_receipts import inputs
from rv3_transfers import using
from rv3_vectors import elements
from rv3_writes import written


def delivery(b, i):
    """Reserve direct deliveries for the rules that require both ends.

    Decide from the consumer, independently of any missing receipt.
    A branch result with several writers is not a direct delivery.
    """
    n = sole(b, i, READS)
    if n is None:
        return False
    e = b.events[n]
    a = only(b.peers(e["at"], "Assignment"))
    if a is None:
        return False
    w = b.events[a]
    p = w["place"]
    l = p["local"]
    if e["op"] == "Use":
        return not p["projection"] and b.root(l) and written(b, a)
    s = w.get("aggregate")
    if e["op"] != "Aggregate" or not s:
        return False
    if p["projection"]:
        # For vec!, distinguish a named vector from a temporary
        # by following the compiler's exact array into the builder.
        if s["kind"] == "array":
            for k in b.kind["CallResult"]:
                q = b.events[k]
                if q["callee"] == "std::boxed::box_assume_init_into_vec_unsafe" and b.root(q["place"]["local"]):
                    c = call(b, k)
                    if c and any(stage == a and src == n for stage, _, src, _, _ in elements(b, c)):
                        return True
        return False
    if b.root(l) and only(b.defs[l]) == a:
        return True
    j = sole(b, a, READS)
    if j is None:
        return False
    r = b.events[j]
    if r["op"] == "Aggregate":
        return True
    if r["op"] == "Use":
        # A replacement variant has a receipt for its single payload.
        put = only(b.peers(r["at"], "Assignment"))
        return (put is not None and (s["kind"] != "enum" or s["arity"] == 1)
                and replacement(b, put))
    if r["op"] == "Call":
        c = call(b, j)
        pos = r["ordinal"]
        arg = c and pos and c.argument(pos - 1)
        if not arg or list(arg[:2]) != b.site(a)["span"]:
            return False
        # products.contents requires a supplied component in each
        # nested product. A nullary variant has none.
        return not any((k := b.definition(src)) is not None
                       and b.events[k].get("aggregate") and inputs(b, k) == {}
                       for src in (inputs(b, a) or {}).values())
    return False


def instruction(b, n):
    read = b.events[n]
    p = read["place"]
    l = p["local"]
    site = b.site(n)
    if (read["op"] != "Use" or p["projection"] or read["fields"] or not read["copy_type"]
            or read["move_out"] or not b.root(l) or b.v[l]["guard_ref"]
            or site["macros"] or site["span"] != site["callsite"]):
        return
    i = only(b.peers(read["at"], "Assignment"))
    if i is None or using(b, i) != n or b.site(i) != site:
        return
    w = b.events[i]
    to = w["place"]["local"]
    if (w["place"]["projection"] or not b.scratch(to) or w["successor"] is not None
            or w["fields"] or w["unsize_slice"] or w["repr"]["glue"] or read["repr"]["glue"]
            or not b.v[to]["copy_type"] or not b.v[l]["copy_type"]
            or b.v[l]["ty"] != b.v[to]["ty"] or b.v[l]["ref"] != b.v[to]["ref"]
            or not b.v[l]["immutable_ref"] == b.v[l]["ref"] == b.v[to]["immutable_ref"]
            or not erased(w["type"]) == b.v[l]["ty"] == erased(read["type"])
            or not resolved_use(b, l, site["span"], True)):
        return
    # A direct operand of ? has a separate delivery receipt. Never
    # replace the paired proof in rv3_link_try by just its first half,
    # even if the second sentence has been removed or contradicted.
    lo, hi = site["span"]
    if any(h[4] == b.owner and h[0] == lo and hi < h[1]
           and b.d.source[hi:h[1]].strip() == b"?" for h in b.d.hir["question"]):
        return
    # The loop operand reader distinguishes the Copy on the dot
    # from the unstated storage and call. Reserve the written span
    # even if a broken use chain can no longer reach the argument.
    if any(b.site(j)["span"] == site["span"] and "Desugaring(ForLoop)" in b.site(j)["lowering"]
           for j in b.kind["CallResult"]):
        return
    for j in b.users[to]:
        block = b.blocks[b.events[j]["at"][0]]
        if (block.get("lang") in ("TryBranch", "IntoIterator") and len(block["arguments"]) == 1
                and block["arguments"][0]["span"] == site["span"]):
            return
    if delivery(b, i):
        return
    # Require a single copy even if other uses have their own marks.
    line = written_row(b, n)
    if any(j != n and b.events[j]["k"] == "Copy" and b.events[j]["place"] == p
           and written_row(b, j) == line for j in b.users[l]):
        return
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and list(u[:2]) == site["span"])
    if use:
        return i, use


def location(b, n, use, m, path):
    v = m.binding
    if (not v or m.endpoints != (m.handle, None) or m.end != m.line
            or (v.start, v.stop) != use[5:7] or v.name != use[-1]
            or b.d.by_definition.get((b.body, v.start, v.stop)) != v
            or not at_lender(b, n, m) or not check_path(b, n, m, path)):
        return False
    if path == "On this path, " and not m.lane:
        return False
    if not path:
        return not any(owner == b.owner and leg[0] <= use[0] < use[1] <= leg[1]
                       and part not in m.lane.split("/") for (owner, part), leg in b.d.legs.items())
    return True


def private(b, i, to, use):
    # A generated break can cover an entire for loop. Use the MIR
    # destination's own span and all of its readers to distinguish
    # an intermediate operand from the result slot of the block.
    s = b.v[to]["source"]
    if (only(b.defs[to]) != i or s["macros"] or s["span"] != list(use[:2])
            or s["callsite"] != s["span"] or b.rows[i]["rule"] or b.reasons[i]
            or any(k.body == b.body and k.local == to for k in b.d.temp_bindings.values())):
        return False
    readers = [j for j in b.users[to] if b.events[j]["k"] in READS | LEND]
    return bool(readers) and all(b.definition(j) == i for j in readers)


def copies(b):
    for n in b.kind["Copy"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        insn = instruction(b, n)
        if not insn:
            continue
        i, use = insn
        l = b.events[n]["place"]["local"]
        to = b.events[i]["place"]["local"]
        what = "immutable reference" if b.v[l]["immutable_ref"] else "value"
        for t, name in anchors(b, l):
            if not at_lender(b, n, t.m):
                continue
            hit = t.match("[Tt]his copies the " + what + " in " + quote(name + "."),
                          "[Cc]opy from " + quote(name + "."),
                          context=lambda m, seq, j, w: location(b, n, use, m, seq[j][0]))
            if agreement(t, hit) is None:
                continue
            if private(b, i, to, use):
                b.record([n, i], [hit], "copy into its private temporary")
            else:
                b.record([n], [hit], "source of copy before merge or delivery", via=[i])
            break
