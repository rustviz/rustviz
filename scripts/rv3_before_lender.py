"""A destructor can release a borrow before its lender leaves scope.

Check both raw drops, or a drop followed by a non-resource ScopeEnd. A
release on the cleanup edge, or at a drop of another occurrence of the
same guard, cannot establish the normal order shown on a return dot.
"""
from rv3_departures import routes
from rv3_destruction import single_runtime
from rv3_destruction_words import checked_site, visible
from rv3_inventory import loc
from rv3_observe import Body, only, statement
from rv3_paths import check_path
from rv3_words import clauses


def ordered(b, m):
    if not m.hit or not m.binding or not visible(b, m, m.binding.local, m.column):
        return
    lens = routes(b.d, b.raw)
    base = m.binding.local
    owner = dict(local=base, projection=[])
    claims = [list(map(statement, clauses(w))) for w in m.words]
    storage = not b.v[base]["needs_drop"]
    if any(len(c) != (2 if storage else 3) for c in claims):
        return
    head = claims[0][0][0]
    if not head or claims[1][0][0] != head:
        return
    def evidence():
        for j in b.users[base]:
            event = b.events[j]
            if event.get("place") != owner:
                continue
            if storage:
                if (event["k"] != "ScopeEnd" or b.site(j).get("ends_slot") != base
                        or not b.v[base]["copy_type"]):
                    continue
            elif event["k"] != "DropSite" or not checked_site(b, j) or single_runtime(b, j) is None:
                continue
            leave = only(lens.origins(event["at"]))
            if (not leave or leave.residual or leave.line != m.line or not lens.lane(m, leave.span)
                    or not check_path(b, j, m, head, leave)):
                continue
            k, offset = event["at"]
            for i in b.kind["DropSite"]:
                prior = b.events[i]
                held = prior["place"]["local"]
                name = b.root(held)
                if (not name or held == base or name == m.column or prior["place"]["projection"]
                        or prior["normal"] != [k, 0] or leave not in lens.origins(prior["at"])
                        or not checked_site(b, i) or single_runtime(b, i) is None):
                    continue
                # This entry runs only StorageDead of the dropped
                # guard before the lender's own exit.
                if offset != 1 or b.sites[loc([k, 0])].get("ends_slot") != held:
                    continue
                for e in b.peers(prior["at"], "LoanEnd"):
                    end = b.events[e]
                    place = end["place"]
                    if (end["imaginary"] or end["successor"] != prior["normal"] or place["local"] != base
                            or [end["successor"], end["loan"]] not in b.raw["region_exits"]
                            or place["projection"] not in ([], ["deref"])):
                        continue
                    loan = only(q for q in b.raw["loans"] if q["loan"] == end["loan"]
                                and q["place"] == place and (q["kind"] == "Shared"
                                or storage and q["kind"] == "Mut { kind: Default }" and place == owner))
                    if not loan:
                        continue
                    first = only(p for p in b.d.marks if p.binding and p.binding.body == m.binding.body
                                 and p.binding.local == held and p.line == m.line and p.hit
                                 and visible(b, p, held, name) and lens.lane(p, leave.span)
                                 and check_path(b, i, p, head, leave)
                                 and tuple(p.words) == tuple(
                                     f"{head}{name} goes out of scope. {what}" for what in
                                     ("Its resource is dropped.", "Resource dropped.")))
                    if not first:
                        continue
                    obj = ("*" if place["projection"] else "") + m.column
                    kind = "immutable" if loan["kind"] == "Shared" else "mutable"
                    words = f"{head}the {kind} borrow of {obj} ends when {name} is dropped. Then {m.column}"
                    if storage:
                        tails = (" goes out of scope.", " leaves scope.")
                    else:
                        tails = (" goes out of scope. Its resource is dropped.",
                                 " goes out of scope. Resource dropped.")
                    if tuple(m.words) == tuple(words+t for t in tails):
                        yield i, e, j, leave
    return only(evidence())


def inspect(d):
    for m in d.marks:
        if not m.binding or m.role != "dot" or not any(
                "borrow of " in s and ("ends after this step." in s and "out of scope" in s
                                       or " is dropped. Then " in s and "out of scope" in s)
                for s in m.words):
            continue
        b = Body(d, d.bodies[m.binding.body], [])
        if not ordered(b, m):
            d.flag(m, "destructor order", [m.binding.local])
        else:
            d.stats["borrow ends at prior destructor"] += 1
