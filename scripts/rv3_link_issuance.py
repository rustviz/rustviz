"""Read the creation of a reference at the lender's own dot.

A Ref rvalue and its store into an unnamed local are one instruction.
The start sentence does not say where the reference goes next. In
particular it cannot discharge a named assignment, a reborrow of that
temporary, a product operand, an activation, or the loan's end.
"""
from rv3_borrows import erased, issue_store, issued, mut_required
from rv3_contact import access_name, field_at, on_site
from rv3_inventory import loc, region_points
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row


def at_lender(b, n, m):
    if on_site(b, n, m):
        return True
    # A match arm's guard lies outside the arm body. Likewise, the
    # second operand of an if-let chain lies before the then-block.
    # Require the exact HIR test on this lane and a preceding variant
    # selection in that test on every history of this instruction.
    if not m.lane or not on_site(b, n, m, anchor=False):
        return False
    a, z = b.site(n)["span"]
    labels = m.lane.split("/")
    for label in labels[:-1]:
        leg = b.d.legs.get((b.owner, label))
        if not leg or not leg[0] <= a < z <= leg[1]:
            return False
    part = labels[-1]
    leg = b.d.legs.get((b.owner, part))
    if not leg:
        return False
    if leg[12] == "match":
        guard = only(g for g in b.d.hir["guard"] if g[4] == b.owner
                     and f"{g[5]}.{g[6]}" == part and g[7:9] == leg[8:10])
        if not guard or not guard[0] <= a < z <= guard[1]:
            return False
        lo, hi = leg[4], leg[8]
    elif leg[12] == "if" and leg[8] <= a < z <= leg[9]:
        lo, hi = leg[8], a
    else:
        return False
    for kind, _, switch, _, i in outcomes(b, b.events[n]["at"][0]):
        if kind != "variant":
            continue
        x, y = b.sites[loc(b.blocks[switch]["end"])]["span"]
        start, stop = b.site(i)["span"]
        if lo <= x < y <= hi and lo <= start < stop <= hi:
            return True
    return False


def reference(b, n):
    """Return the other half of an exact, typed Ref instruction."""
    q = b.events[n]
    slot = q["store"]["local"]
    if q["store"]["projection"] or not b.scratch(slot):
        return
    store = issue_store(b, n)
    if store is None or only(b.peers(q["at"], LEND)) != n:
        return
    write = b.events[store]
    v = b.v[slot]
    shared = q["kind"] == "Shared"
    if (not v["ref"] or v["copy_type"] != shared or v["immutable_ref"] != shared
            or erased(write["type"]) != v["ty"] or write["successor"] is not None
            or not v["ty"].startswith("&") or v["ty"].startswith("&mut ") == shared):
        return
    if q["k"] == "Borrow":
        if issued(b, store) != n:
            return
    elif q["k"] != "Reservation" or q["kind"] != "Mut { kind: TwoPhaseBorrow }":
        return
    # A shared reborrow through &T can lack a BorrowIndex. In that
    # case the assignment and inferred region still have to exist.
    if q["loan"] is None:
        p = q["place"]
        if (not shared or not b.v[p["local"]]["immutable_ref"]
                or p["projection"][:1] != ["deref"]
                or any(loan["at"] == q["at"] for loan in b.raw["loans"])):
            return
        regions = b.raw["inferred"]
    else:
        if bool(b.raw["loans"][q["loan"]].get("activate")) != (q["k"] == "Reservation"):
            return
        regions = b.raw["indexed"]
    if tuple(q["at"]) in region_points(regions.get(str(q["region"]), "")):
        return store


def subject(b, n, m, *, roles=("dot",)):
    """Resolve the exact access, including every field, to this mark.

    Require one HIR use of this definition inside the instruction span.
    In particular a same-named binding in an adjacent arm, or a field
    of the same type on this root, cannot select the reference.
    """
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    site = b.site(n)
    if (not m.binding or m.role not in roles or m.end != m.line
            or m.endpoints != (m.handle, None) or not at_lender(b, n, m)
            or site["macros"] or site["span"] != site["callsite"]):
        return
    label = access_name(b, n, m)
    if not label:
        return
    a, z = site["span"]
    key = m.binding
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z)
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    fields = q["fields"]
    steps = p["projection"]
    if steps[:1] == ["deref"] and not b.v[l]["ref"]:
        return
    path = ()
    span = use[:2]
    for step in steps:
        if step == "deref":
            continue
        if not isinstance(step, dict) or "field" not in step or len(path) >= len(fields):
            return
        name = fields[len(path)]
        path += (step["field"],)
        part = only(f for f in b.d.hir["field"] if f[4] == b.owner
                    and f[6:8] == span and a <= f[0] < f[1] <= z)
        if (not part or str(part[-1]) != name
                or field_at(b.d.members[key], path) != name):
            return
        span = part[:2]
    from rv3_contact import column
    if len(path) != len(fields) or (m.column != label.lstrip("*")
            and (path or column(b,l,m) != label.lstrip("*"))):
        return
    if span != (a, z) and not only(h for h in b.d.hir["address"]
                                   if h[4] == b.owner and h[:2] == (a, z)):
        return
    if not path:
        src = b.v[l]["ty"]
        for _ in steps:
            if not src.startswith("&"):
                return
            src = src[5:] if src.startswith("&mut ") else src[1:]
        kind = "&" if q["kind"] == "Shared" else "&mut "
        if b.v[q["store"]["local"]]["ty"] != kind + src:
            return
    return label


def unique_path(b, n, m, prefix, *, distinguished=()):
    """A generic start must distinguish a second issue in either style."""
    if not check_path(b, n, m, prefix):
        return False
    if prefix == "On this path, " and not m.lane:
        return False
    q = b.events[n]
    if not prefix:
        a, z = b.site(n)["span"]
        # On a merged column a borrow confined to an arm needs the
        # arm in words if the lane doesn't supply it.
        if not on_site(b, n, m) or any(owner == b.owner and leg[0] <= a < z <= leg[1]
               and part not in m.lane.split("/")
               for (owner, part), leg in b.d.legs.items()):
            return False
    for j in b.users[q["place"]["local"]]:
        other = b.events[j]
        if (j != n and j not in distinguished and other["k"] in LEND and other["place"] == q["place"]
                and (other["kind"] == "Shared") == (q["kind"] == "Shared")
                and written_row(b, j) == m.line and at_lender(b, j, m)
                and check_path(b, j, m, prefix)):
            return False
    return True


def paired(b, n, t, explain, brief, *, distinguished=()):
    """The path must select the same occurrence in both styles."""
    def selects(m, seq, i, width):
        return unique_path(b, n, m, seq[i][0], distinguished=distinguished)

    hit = t.match(explain, brief, context=selects)
    if hit:
        left, right = (seq[start][0] for seq, (start, _) in zip(t.words, hit[1:], strict=True))
        if left == right:
            return hit


def continuation(b, n, t, explain, brief):
    """An arm can be named on the immediately preceding last-use clause.

    Check that very use on this same instruction. Include the clause
    itself in the citation so neither it nor its condition can vanish.
    """
    q = b.events[n]
    l = q["place"]["local"]
    if q["place"]["projection"] != ["deref"] or not b.v[l]["ref"]:
        return
    last = only(b.peers(q["at"], "ReferenceLastUse", dict(local=l, projection=[])))
    if last is None or b.events[last]["also_defines"]:
        return
    name = quote(t.m.column + ".")
    intro = "[Tt]his is the last direct use of the reference in " + name
    short = "[Ll]ast direct use of " + name
    hit = paired(b, n, t, [intro, explain], [short, brief])
    if hit and all(seq[i][0] and not seq[i+1][0]
                   for seq, (i, _) in zip(t.words, hit[1:], strict=True)):
        return last, hit


def starts(b):
    for n in b.kind["Borrow"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        q = b.events[n]
        l = q["place"]["local"]
        if not b.root(l):
            continue
        store = reference(b, n)
        if store is None:
            continue
        a, z = b.site(n)["span"]
        # For a value-bearing jump, this slot can also be the result
        # of the block. Starting the borrow does not say what the
        # break gives to the block's consumer.
        jumps = any(owner == b.owner and kind == "break" and x < a < z <= y
                    for x, y, _, _, owner, _, _, kind in b.d.hir["jump"])
        indices = [n] if jumps else [n, store]
        shared = q["kind"] == "Shared"
        kind = "immutable" if shared else "mutable"
        for t in b.participants[l]:
            m = t.m
            if m.role != "dot" or not (actor := subject(b, n, m)):
                continue
            required = not shared and mut_required(b, m, q["place"])
            why = "requires mut on " + m.column.split(".")[0]
            full = f"{kind} borrow of {actor} starts here" + (f" ({why})" if required else "")
            short = f"{actor} borrowed ({kind}" + (f", {why}" if required else "")
            forms = "[Tt]he " + quote(full + "."), quote(short + ").")
            hit = paired(b, n, t, *forms)
            if (not hit and required and not jumps and not q['place']['projection']
                    and actor == m.column):
                compact = quote(f"Rust borrows {actor} mutably here ({why}).")
                hit = paired(b, n, t, compact, forms[1])
            if hit:
                if jumps:
                    b.record(indices, [hit], "borrow within a break expression", via=[store])
                else:
                    b.record(indices, [hit], "borrow and temporary reference at the lender")
                break
            from rv3_receipt_order import after_receipt
            if not jumps and (receipt := after_receipt(b, n, t, *forms)):
                hit, via = receipt
                b.record(indices, [hit], "reborrow immediately after the reference binding", via=list(via))
                break
            pair = continuation(b, n, t, *forms)
            if pair:
                last, hit = pair
                b.record(indices, [hit], "reborrow at the qualified last use", via=[last, store] if jumps else [last])
                break
