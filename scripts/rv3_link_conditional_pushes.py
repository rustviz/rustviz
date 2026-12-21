"""Both paths through a conditional field of an argument.

One arm copies a reference or makes a reborrow through it. The
other takes a new address and reborrows it. Identify both sources,
the other (unconditional) field, and the call that takes the pair.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, mut_required
from rv3_contact import column, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_destructure import alternatives
from rv3_link_field_joins import predicate
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_joined_values import condition
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_phases import reservation
from rv3_link_pushed_pairs import triggers
from rv3_link_reused_fields import read
from rv3_link_supplied_refs import input_store, moved, target
from rv3_observe import only
from rv3_paths import check_path, direct_outcome, written_row
from rv3_receipts import inputs
from rv3_transfers import using


OTHER = "In the else branch, "
FIRST = "the first field of push’s argument"
SECOND = "the second field of push’s argument"


def split(b, i, n, reserve):
    """Both writes of this temporary, identified by the same bool and HIR expression."""
    u = b.events[n]
    l = u["place"]["local"]
    ds = b.defs[l]
    if (u["k"] != "Move" or not u["move_out"] or not u["copy_type"] or u["fields"]
            or u["place"]["projection"] or not b.scratch(l) or b.users[l] != [n] or len(ds) != 2
            or not b.v[l]["immutable_ref"] or erased(u["type"]) != b.v[l]["ty"]
            or b.site(n) != b.site(i) or not alternatives(b, l, n, ds)):
        return
    head = b.events[reserve]["at"][0]
    branch = b.blocks[head]
    test = branch.get("tested")
    span = member(b, i, n)
    if (not span or not test or test["projection"] or len(branch["targets"]) != 2
            or not branch["checked"] or branch["checked_targets"] != branch["targets"]
            or not branch["real"] or branch["cleanup"] or branch.get("invalid")):
        return
    cue = predicate(b, branch, True)
    legs = [h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == span]
    if not cue or len(legs) != 2:
        return
    ends, arms = set(), {}
    merged = (b.events[n]["at"][0], 0)
    for j in ds:
        w = b.events[j]
        block = w["at"][0]
        leg = b.blocks[block]
        outcome = direct_outcome(b, head, block)
        if (not outcome or outcome[0] != "bool" or outcome[1] in arms
                or b.pred.get((block, 0)) != {tuple(branch["end"])}
                or not leg["checked"] or leg["targets"] != [list(merged)]
                or leg["checked_targets"] != leg["targets"] or leg.get("invalid")
                or w["k"] != "Assignment" or w["place"] != u["place"] or w["type"] != u["type"]
                or w["successor"] or w["fields"] or w["unsize_slice"] or b.site(j)["macros"]
                or not condition(b, head, outcome[1], b.site(j)["span"], legs)):
            return
        arms[outcome[1]] = j
        ends.add(tuple(leg["end"]))
    if b.pred.get(merged) == ends and len(ends) == 2:
        w = only(b.defs[test["local"]])
        return arms[True], arms[False], cue, [w, using(b, w), sole(b, w)]


def marks(b, j, sent, cue, *, pair=True):
    l = b.events[j]["place"]["local"]
    name = b.root(l)
    line = written_row(b, j)
    if not name or not resolved_use(b, l, b.site(j)["span"], False):
        return
    if pair:
        ts = triggers(b, l, line)
    else:
        ts = [only(t for t in b.participants[l] if t.m.role == "dot" and t.m.line == line)]
    if not ts:
        return
    for t in ts:
        if not t:
            return
        m = t.m
        key = m.binding
        if (not m.hit or m.lane or m.end != line or column(b, l, m) != name or m.endpoints != (m.handle, None)
                or not key or (key.local, key.body, key.name) != (l, b.body, name)
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not on_site(b, j, m) or not on_site(b, sent, m) or not check_path(b, j, m, cue)):
            return
        a, z = b.site(j)["span"]
        use = only(h for h in b.d.hir["use"] if h[4] == b.owner and a <= h[0] < h[1] <= z)
        if (not use or use[5:7] != (key.start, key.stop) or use[-1] != name
                or not {(key.start, key.stop), use[:2]} <= b.d.tokens.get(m.handle, set())
                or m.symbols[0].partition("@")[0] != name or m.symbols[1]):
            return
        if b.events[j]["k"] == "Copy":
            if b.source(j) != name:
                return
        else:
            label = ("*" if b.events[j]["place"]["projection"] else "") + name
            if subject(b, j, m, roles=("dot", "call")) != label:
                return
    return ts


def chosen(b, first, other, cue, sent, reserve):
    copy = b.events[first]["op"] == "Use"
    j = using(b, first) if copy else issued(b, first)
    if j is None or b.site(j) != b.site(first):
        return
    q = b.events[j]
    l = q["place"]["local"]
    p = dict(local=l, projection=[])
    name = b.root(l)
    if (not name or not b.v[l]["immutable_ref"] or b.v[l]["ty"] != erased(b.events[first]["type"])
            or q["fields"] or b.events[first]["auto_ref"] == copy):
        return
    if copy:
        if (q["k"] != "Copy" or q["place"] != p or q["move_out"] or q["ordinal"] != 0
                or not q["copy_type"] or erased(q["type"]) != b.v[l]["ty"]):
            return
    elif (q["place"]["projection"] != ["deref"] or q["loan"] is not None
          or reference(b, j) != first or not includes(b, j, sent)):
        return
    head = b.blocks[b.events[reserve]["at"][0]]
    end = only(b.peers(q["at"], "ReferenceLastUse", p))
    branch = only(b.peers(head["end"], "ReferenceBranch", p))
    if (end is None or branch is None or b.events[end]["also_defines"] or b.events[branch]["imaginary"]
            or b.events[branch]["successor"] != [b.events[other]["at"][0], 0]):
        return
    ts = marks(b, j, sent, cue, pair=not copy)
    if not ts:
        return
    full = [(OTHER, f"there are no more direct uses of the current reference in {name}."),
            (cue, f"this is the last direct use of the current reference in {name}.")]
    brief = [(OTHER, f"no more direct uses of the current reference in {name}."),
             (cue, f"last direct use of the current reference in {name}.")]
    if copy:
        full[:0] = [(cue, f"this copies the immutable reference in {name}."),
                    (cue, f"this provides a copy of {name} for {FIRST}.")]
        brief[:0] = [(cue, f"copy from {name}."), (cue, f"a copy of {name} supplies {FIRST}.")]
    else:
        full.insert(0, (cue, f"the immutable borrow of *{name} starts here."))
        brief.insert(0, (cue, f"*{name} borrowed (immutable)."))
        full.append((cue, f"this provides an immutable reference to *{name} for {FIRST}."))
        brief.append((cue, f"an immutable reference to *{name} supplies {FIRST}."))
    if all(t.words == [full, brief] and not check_path(b, other, t.m, cue)
           and check_path(b, other, t.m, OTHER) for t in ts):
        return [(t.target, [0, 4], [0, 4]) for t in ts], [j, end, branch]


def given(b, src, adjusted, sent, cue, goal):
    ts = marks(b, src, sent, cue)
    if not ts:
        return
    name = b.root(b.events[src]["place"]["local"])
    ex = [("the" if cue else "The") + f" immutable borrow of {name} starts here."]
    br = [f"{name} borrowed (immutable)."]
    if adjusted:
        ex.append(f"Rust borrows {name} immutably for a reborrow into {goal}.")
        br.append(f"Borrow {name} immutably for a reborrow into {goal}.")
    ex.append(f"This provides an immutable reference to {name} for {goal}.")
    br.append(f"an immutable reference to {name} supplies {goal}.")
    hits = [read(t, cue, ex, br) for t in ts]
    if all(hits):
        return hits


def fallback(b, w, sent):
    j = issued(b, w)
    if j is None or reference(b, j) != w:
        return
    q = b.events[j]
    a = only(b.defs[q["place"]["local"]])
    if (a is None or sole(b, a, {"Borrow"}) != j or q["place"]["projection"] != ["deref"]
            or q["loan"] is not None or not includes(b, j, sent)
            or b.site(a) != b.site(w) or b.site(j) != b.site(w)
            or erased(b.events[a]["type"]) != erased(b.events[w]["type"])):
        return
    src = issued(b, a)
    if (src is None or reference(b, src) != a or b.events[src]["kind"] != "Shared"
            or b.events[src]["place"]["projection"] or b.events[src]["loan"] is None
            or b.events[a]["fields"] or b.events[a]["auto_ref"] != b.events[w]["auto_ref"] or b.events[a]["unsize_slice"]
            or not same_loan(b, b.events[src]) or b.events[src]["region"] == q["region"]
            or not includes(b, src, j) or not includes(b, src, sent) or not path_to(b, src, j)
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == tuple(b.site(src)["span"]))):
        return
    if hits := given(b, src, True, sent, OTHER, FIRST):
        return hits, [src, a, j]


def delivery(b, ph, i, sent):
    agg = b.events[i]
    slots = inputs(b, i)
    if (not slots or agg["aggregate"] != dict(kind="tuple", arity=2, constants=[])
            or agg["auto_ref"] or agg["successor"] or not moved(b, i, sent) or not b.events[sent]["copy_type"]
            or b.site(sent) != ph.invoke.site or only(target(b, i, sent)) != "push’s argument"):
        return
    u, v = slots[0], slots[1]
    route = split(b, i, u, ph.reserve)
    a = b.definition(v)
    if (not route or a is None or not moved(b, a, v) or b.site(v) != b.site(i)
            or not b.events[v]["copy_type"] or member(b, i, v) != tuple(b.site(a)["span"])
            or erased(agg["type"]) != f"({erased(b.events[u]['type'])}, {erased(b.events[v]['type'])})"):
        return
    first, other, cue, via = route
    yes = chosen(b, first, other, cue, sent, ph.reserve)
    no = fallback(b, other, sent)
    constant = input_store(b, v, a, sent)
    if not yes or not no or not constant:
        return
    src, start, loan = constant
    if (b.events[src]["place"]["projection"] or b.events[src]["kind"] != "Shared"
            or b.events[start]["fields"] or b.events[start]["unsize_slice"]
            or b.events[a]["auto_ref"] != (src != loan) or b.events[start]["auto_ref"] != (src != loan)
            or b.events[other]["auto_ref"] != (b.events[first]["op"] == "Ref")):
        return
    right = given(b, src, src != loan, sent, "", SECOND)
    if not right:
        return
    refs = [*yes[0], *no[0], *right]
    indices = [i, u, sent]
    if b.events[first]["op"] == "Use":
        indices.extend([first, other])
    return indices, refs, [*via, first, other, *yes[1], *no[1], v, a, src, start, loan]


def conditional_pushes(b):
    for j in b.kind["Reservation"]:
        ph = reservation(b, j)
        if not ph or not ph.method() or ph.end is None:
            continue
        c = ph.invoke
        if (c.block["callee"] != "std::vec::Vec::<T, A>::push" or set(c.args) != {1, 2}
                or not c.block["checked"] or c.block["targets"] != c.block["checked_targets"]):
            continue
        sent = c.args[2]
        i = b.definition(sent)
        if i is None or b.events[i]["k"] != "Assignment" or not b.events[i].get("aggregate"):
            continue
        q = b.events[j]
        p = q["place"]
        name = b.root(p["local"])
        if (not name or p["projection"] or not same_loan(b, q) or b.events[ph.move]["fields"]
                or b.events[ph.store]["fields"] or b.events[ph.store]["unsize_slice"]
                or b.v[p["local"]]["ty"] != f"std::vec::Vec<{erased(b.events[i]['type'])}>"):
            continue
        ts = marks(b, j, sent, "", pair=False)
        if not ts or not mut_required(b, ts[0].m, p):
            continue
        hit = read(ts[0], "", [f"The call needs a mutable reference to {name} (requires mut on {name}).",
                               f"This call borrows {name} mutably.", f"The mutable borrow of {name} ends when push returns."],
                   [f"The call needs mutable access to {name} (requires mut on {name}).",
                    f"Mutable borrow of {name} for the call.", f"The mutable borrow of {name} ends on return from push."])
        proof = delivery(b, ph, i, sent) if hit else None
        if proof and len({x[0] for x in proof[1]}) == len(proof[1]):
            ids, refs, via = proof
            record(b, ids, [*refs, hit], "both arms of a reference pair supplied to push",
                   [*via, *ph.cuts(), c.result, ph.end])
