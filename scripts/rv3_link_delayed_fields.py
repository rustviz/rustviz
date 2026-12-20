"""Reference supplied to one field inside a conditional initializer.

The struct, its field and the arrow must identify the same selected
value. Check the reborrow behind the arrow separately from the written
operand. Some written &mut operands travel through an extra Ref.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_contact import column, on_site
from rv3_link_branch_products import condition
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_offers import member
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_updates import dot
from rv3_members import position
from rv3_observe import LEND, only, quote
from rv3_receipts import inputs, receipt


def field(b, n):
    r = b.events[n]
    if (r["op"] != "Aggregate" or r["ordinal"] != 0 or r["fields"] or r["place"]["projection"]
            or not r["move_out"]):
        return
    a = b.definition(n)
    i = only(b.peers(r["at"], "Assignment"))
    if i is None or a is None or sole(b, a) != n:
        return
    w, s = b.events[i], b.events[a]
    k = w["place"]["local"]
    u = b.v[k]
    agg = w.get("aggregate")
    if (not agg or agg["kind"] != "struct" or agg["variant"] != 0 or agg["arity"] != 1
            or agg["name"] != agg["adt"] or agg["constants"] or len(agg["fields"]) != 1
            or inputs(b, i) != {0: n} or w["fields"] or w["place"]["projection"] or w["successor"]
            or w["unsize_slice"] or b.site(i) != b.site(n) or not b.root(k) or not u["user"]
            or u["guard_ref"] or u["ty"] != erased(w["type"]) or u["needs_drop"] != w["repr"]["glue"]
            or s.get("op") != "Ref" or s["place"] != r["place"] or s["type"] != r["type"]
            or s["fields"] or s["unsize_slice"] or not s["auto_ref"] or s["repr"]["glue"]
            or r["repr"]["glue"] or s["at"] != [r["at"][0], r["at"][1]-1]):
        return
    arg = member(b, i, n)
    j = issued(b, a)
    if (not arg or j is None or b.site(j) != b.site(a) or reference(b, j) != a
            or not arg == tuple(b.site(j)["span"]) == tuple(b.site(j)["callsite"])
            or b.site(j)["macros"]):
        return
    q = b.events[j]
    l = q["place"]["local"]
    v = b.v[l]
    slot = b.v[r["place"]["local"]]
    origin = only(b.defs[l])
    if (q["k"] != "Borrow" or q["place"]["projection"] != ["deref"] or q["fields"]
            or not same_loan(b, q) or not includes(b, j, n) or origin is None or not b.reaches(origin, j)
            or not v["ref"] or not slot["ref"] or not v["ty"] == slot["ty"] == erased(s["type"])
            or not r["copy_type"] == slot["copy_type"] == slot["immutable_ref"] == v["immutable_ref"]
            or v["guard_ref"] or b.events[origin]["place"] != dict(local=l, projection=[])):
        return
    if v["immutable_ref"]:
        if (not b.root(l) or not v["user"] or q["kind"] != "Shared" or q["loan"] is not None
                or b.source(j) != b.root(l)):
            return
        return i, k, j, l, [a, n], [j, origin, i]
    explicit = issued(b, origin)
    if (explicit is None or not b.scratch(l) or b.site(origin) != b.site(j) or b.site(explicit) != b.site(j)
            or not b.events[origin]["auto_ref"] or b.events[origin]["at"] != [q["at"][0], q["at"][1]-1]
            or sole(b, origin, LEND) != j or reference(b, explicit) != origin
            or q["kind"] != "Mut { kind: Default }" or q["loan"] is None
            or any(b.rows[qid]["rule"] != "C8" for qid in (j, a))):
        return
    e = b.events[explicit]
    h = e["place"]["local"]
    if (not b.root(h) or e["place"]["projection"] or e["fields"] or e["kind"] != q["kind"]
            or e["loan"] in (None, q["loan"]) or e["region"] == q["region"] or not same_loan(b, e)
            or not includes(b, explicit, j) or not includes(b, explicit, n)
            or b.source(j) != "&mut "+b.root(h) or b.v[h]["guard_ref"]
            or not only(r for r in b.d.hir["address"] if r[:2] == arg and r[4] == b.owner)):
        return
    return i, k, explicit, h, [n], [explicit, origin, j, a, i]


def routed(b, i, n, k, j, l, t):
    m = t.m
    if (m.role != "arrow" or m.lane or m.line != m.end or m.binding or m.column or m.handle
            or not on_site(b, j, m) or not on_site(b, i, m)):
        return
    x, y = m.endpoints
    left, right = (b.binding(m, h) for h in (x, y))
    slot = ((i, 0),)
    dst = position(b, i, slot, m, 1)
    src = column(b, l, m, 0)
    if (not left or not right or not src or not dst or left.local != l or right.local != k
            or dst != b.d.columns.get(y) or (src, dst) != tuple(s.partition("@")[0] for s in m.symbols)
            or b.d.members[right].get((0,)) != b.events[i]["aggregate"]["fields"][0]):
        return
    definition = left.start, left.stop
    a, z = b.site(j)["span"]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[5:7] == definition
               and a <= h[0] < h[1] == z and h[-1] == left.name)
    if (not use or use[:2] not in b.d.tokens[x] or definition not in b.d.tokens[x]
            or b.d.by_definition.get((b.body, *definition)) != left
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[:2] == definition
                        and h[-1] == left.name)):
        return
    if b.events[j]["kind"] == "Shared":
        noun = "an immutable reference to *" + src
        whats = "an immutable reborrow through " + src
        hit = t.match(quote(dst + " receives " + noun + "."), quote("*"+src+" borrowed for "+dst+" (immutable)."))
    else:
        if not only(r for r in b.d.hir["editable"] if r[:2] == definition and r[4]):
            return
        whats = "a mutable reference"
        noun = whats + " to " + src
        hit = t.match("[Tt]he mutable borrow of " + quote(src+" starts here (requires mut on "+src+")."),
                      quote(src+" borrowed (mutable, requires mut on "+src+")."))
    cue = agreement(t, hit)
    if not cue or cue == "On this path, " or not all(condition(b, r, m, cue) for r in (i, j)):
        return
    def selected(u):
        return (u.m.binding == right and dot(b, i, u.m) and anchored(b, u.m) and u.m.lane
                and condition(b, i, u.m, cue) and u.m.symbols == (u.m.column, ""))
    root = only(u for u in b.participants[k] if selected(u) and column(b, k, u.m) == right.name)
    child = only(u for u in b.participants[k] if selected(u) and u.m.handle == y and position(b, i, slot, u.m) == dst)
    if not root or not child or root.m.lane != child.m.lane:
        return
    decl = initializer(b, i, right)
    got = receipt(b, i, root, right.name, {0: n})
    if (not decl or decl[9] <= m.line or not got or got[1] or agreement(root, got[0]) != cue
            or not decl[6] <= decl[10] < decl[11] < decl[0] < decl[1] <= decl[7]):
        return
    row = only(idx for idx, physical in b.d.physical.items() if physical == decl[9])
    if not row:
        return
    tail = whats + f" once the let ends on L{row}."
    end = child.match(["[Tt]his prepares " + quote(noun+" for "+dst+"."), quote(dst+" holds "+tail)],
                      [quote(noun+" prepared for "+dst+"."), quote(dst+" gets "+tail)],
                      context=lambda mark, seq, r, size: seq[r][0] == cue and not seq[r+1][0])
    if end and agreement(child, end) == cue:
        return [hit, got[0], end]


def delayed_fields(b):
    for n in b.kind["Move"]:
        if b.reasons[n] or b.rows[n]["rule"]:
            continue
        proof = field(b, n)
        if not proof:
            continue
        i, k, j, l, ids, via = proof
        hits = only(h for t in b.overlays[1, k] if (h := routed(b, i, n, k, j, l, t)))
        if hits:
            b.record(ids, hits, "reference prepared for a selected struct field", via=via)
