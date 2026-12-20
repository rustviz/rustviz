"""A loan ends on one branch edge and on return from a call on the other.

The caption names the loan and both paths on the common source row.
Require both exact NLL exits and a forced normal continuation from the
opposite edge to the call. An unrelated call on this row is no witness.
"""
from collections import defaultdict

from rv3_borrows import FORMATTERS, erased, issued, issue_store, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import access_name, anchors, on_site, qualifier, ref_kind, resolved_use
from rv3_end_origins import switch
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference
from rv3_link_o_fallthrough import source
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_link_shared import last_call
from rv3_observe import LEND, READS, only, quote
from rv3_paths import outcomes, written_row
from rv3_scope_exits import forced


def receiver(b, i, a):
    q = b.events[i]
    act = only(n for n in b.kind["Activation"] if b.events[n]["loan"] == q["loan"])
    if act is None:
        return
    e = b.events[act]
    c = call(b, act)
    if (not c or e["at"] != b.raw["loans"][q["loan"]].get("activate") or e["place"] != q["place"]
            or c.block.get("call_source") != "Normal" or not c.block.get("method")
            or not c.written or c.written[-1] != "method" or c.target() not in c.names()
            or c.block.get("bare_receiver") != b.site(i)["span"] or set(c.args) != {1}
            or b.events[c.args[1]]["place"] != q["store"] or b.definition(c.args[1]) != a
            or b.events[c.args[1]]["k"] != "Move" or not b.events[c.args[1]]["move_out"]):
        return
    return [act, c.args[1], c.result]


def origin(b, i):
    q = b.events[i]
    p = q["place"]
    l, k = p["local"], q["store"]["local"]
    a = issue_store(b, i)
    site = b.site(i)
    if (not b.root(l) or p["projection"] not in ([], ["deref"]) or q["fields"]
            or q["store"]["projection"] or b.v[k]["guard_ref"] or a is None or only(b.defs[k]) != a
            or b.events[a]["successor"] is not None or b.site(a) != site or site["macros"]
            or site["span"] != site["callsite"] or not resolved_use(b, l, site["span"], False)):
        return
    ty = b.v[l]["ty"]
    if p["projection"]:
        if not b.v[l]["ref"] or not ty.startswith("&mut "):
            return
        ty = ty[5:]
    if b.v[k]["ty"] != ("&" if q["kind"] == "Shared" else "&mut ") + ty:
        return
    via = [i, a]
    if q["k"] == "Reservation":
        activation = receiver(b, i, a)
        if not activation or reference(b, i) != a:
            return
        via.extend(activation)
    elif (q["k"] != "Borrow" or issued(b, a) != i or "activate" in b.raw["loans"][q["loan"]]
          or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == site["span"])):
        return
    if not b.root(k):
        if reference(b, i) == a:
            return via, ""
        return
    names = {(t.m.binding, name) for t, name in anchors(b, k) if on_site(b, i, t.m)
             and t.m.endpoints == (t.m.handle, None) and t.m.line == t.m.end and binding(b, t.m.binding, k)}
    pair = only(names)
    if pair and b.v[k]["user"]:
        key, name = pair
        decl = b.d.decls.get(key)
        if decl and only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[6:10] == decl
                         and h[10] <= key.start < key.stop <= h[11] and list(h[:2]) == site["span"]):
            return via, " created for " + name


def returning(b, n):
    e = b.events[n]
    c = call(b, n)
    if (not c or b.events[c.result]["successor"] != e["successor"] or not c.block["checked"]
            or c.block["targets"] != c.block["checked_targets"] or c.block["cleanup"]
            or edges(b, e["at"]) != [tuple(e["successor"])] or b.site(n) != c.site):
        return
    mac = macro_call(b, n)
    if mac:
        if FORMATTERS.get(mac[1]) != c.block["callee"]:
            return
    elif (not c.written or not c.target() or c.target() not in c.names()
          or c.block.get("call_source") != "Normal" or c.site["span"] != c.site["callsite"]):
        return
    return c.result


def holder(b, i, n, j, test, take):
    """Separate a binding copied in an arm or moved before the fork
    from the direct shared reborrow already read by common_end."""
    q, e = b.events[i], b.events[n]
    p = q["store"]
    dst = p["local"]
    if not b.root(dst):
        return []
    a = issue_store(b, i)
    cut = only(h for h in b.peers(e["at"], "ReferenceBranch", p)
               if b.events[h]["successor"] == e["successor"] and not b.events[h]["imaginary"])
    last = only(h for h in b.kind["ReferenceLastUse"] if b.events[h]["place"] == p
                and not b.events[h]["also_defines"])
    if last is None:
        return
    at = b.events[last]["at"]
    read = only(b.peers(at, READS, p))
    if read is None:
        if (cut is None or q["kind"] == "Shared" and not q["place"]["projection"]
                or not b.reaches(a, n) or not b.reaches(a, j)):
            return
        trace = last_call(b, e["at"][0], take, j, p)
        if trace and last in trace:
            return [cut, *trace]
        return
    w = only(b.peers(at, "Assignment"))
    op = b.events[read]
    if (w is None or op["op"] != "Use" or op["ordinal"] != 0 or not b.reaches(a, read)
            or not resolved_use(b, dst, b.site(read)["span"], True) or b.events[w]["op"] != "Use"
            or b.events[w]["place"]["projection"] or erased(op["type"]) != b.v[dst]["ty"]
            or erased(b.events[w]["type"]) != b.v[dst]["ty"]):
        return
    if q["kind"] == "Shared":
        if (cut is not None and op["k"] == "Copy" and op["copy_type"] and b.reaches(a, n)
                and at[0] == take and b.root(b.events[w]["place"]["local"])):
            return [cut, last, read, w]
        return
    # The holder was moved into Some before the test. The reference
    # slot dies there, but the loan continues until the selected cut.
    if (cut is not None or op["k"] != "Move" or not op["move_out"] or op["copy_type"]
            or test[0][0] != "variant" or not b.scratch(b.events[w]["place"]["local"])):
        return
    d = test[1][1]
    init = only(h for h in b.defs[b.events[d]["input"]["local"]]
                if b.events[h]["place"] == b.events[d]["input"] and b.reaches(h, d))
    if init is None or b.events[init]["op"] != "Aggregate":
        return
    product = b.events[init]
    if product["aggregate"] != dict(adt="Option", name="Some", kind="enum", arity=1, fields=["0"],
                                     constants=[], destructor=False, variant=1):
        return
    part = only(b.peers(product["at"], "Move", b.events[w]["place"]))
    if (part is not None and b.events[part]["op"] == "Aggregate" and b.events[part]["ordinal"] == 0
            and b.events[part]["move_out"] and b.reaches(w, part)):
        return [last, read, w, part, init]


def pair(b, i, n, j):
    left, right = b.events[n], b.events[j]
    k, x = left["at"][0], left["successor"][0]
    z = right["at"][0]
    bb = b.blocks[k]
    if (not switch(b, n) or not bb["checked"] or bb["checked_targets"] != bb["targets"]
            or len(bb["targets"]) != 2 or len(edges(b, left["at"])) != 2 or k == z
            or left["successor"][1] or x in (k, z) or b.blocks[x]["cleanup"] or not b.blocks[x]["real"]):
        return
    take = only(w for w in bb["targets"] if w != left["successor"])
    if (not take or take[1] or take[0] == k or b.pred[take[0], 0] != {tuple(left["at"])}
            or not forced(b, b.events[i]["at"][0], k) or not forced(b, take[0], z)
            or not continuous(b, i, n) or not continuous(b, i, j)):
        return
    skip, work = decision(b, k, x), decision(b, k, take[0])
    if (not skip or not work or skip[1] != work[1] or skip[0][0] != work[0][0]
            or skip[0][1] == work[0][1] or work[0] not in outcomes(b, z)):
        return
    proof = list(skip[1])
    if skip[0][0] == "variant":
        chain = source(b, skip[1][1])
        if chain is None:
            return
        proof.extend(chain)
    result = returning(b, j)
    through = holder(b, i, n, j, skip, take[0])
    if result is not None and through is not None:
        return [*proof, *through, result]


def receipt(b, i, n, j, suffix):
    p = b.events[i]["place"]
    l = p["local"]
    kind = ref_kind(b.v[b.events[i]["store"]["local"]])
    for t, _ in anchors(b, l):
        m = t.m
        if (m.lane or m.endpoints != (m.handle, None) or m.line != m.end or not binding(b, m.binding, l)
                or not on_site(b, n, m) or not on_site(b, j, m) or not (label := access_name(b, i, m))):
            continue
        stem = quote(f"The {kind} borrow of {label}{suffix} ends")
        full = stem + r" here on both paths\."
        short = stem + r" on both paths\."
        hit = t.match(full, short, context=qualifier(b, n))
        if (agreement(t, hit) == "" and hit == t.match(full, short, context=qualifier(b, j))):
            yield hit


def run(b):
    loans = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        q = b.events[n]
        if q["loan"] is not None:
            loans[q["loan"]].append(n)
    for key, ends in loans.items():
        if len(ends) != 2 or any(b.rows[n]["rule"] or b.reasons[n] for n in ends):
            continue
        n = only(j for j in ends if switch(b, j))
        if n is None:
            continue
        j = next(e for e in ends if e != n)
        row = written_row(b, n)
        if row is None or written_row(b, j) != row:
            continue
        i = only(z for kind in LEND for z in b.kind[kind] if b.events[z]["loan"] == key)
        if i is None or b.rows[i]["rule"] or not (start := origin(b, i)):
            continue
        via, suffix = start
        if any(k != key and sum(b.events[h]["place"] == b.events[i]["place"] and written_row(b, h) == row
                               for h in siblings) >= 2 for k, siblings in loans.items()):
            continue
        path = pair(b, i, n, j)
        if path and (hit := only(receipt(b, i, n, j, suffix))):
            b.record([n, j], [hit], "loan ends at test and on opposite call return", via=list(dict.fromkeys(via + path)))
