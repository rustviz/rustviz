"""A written address used as the whole scrutinee for a single binding.

Check both the start at the lender and the explicit transfer to the
pattern. The private Ref may be a row of its own. The named binding
can be on the next line, and its type alone never selects the input.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, mut_required
from rv3_contact import anchors, indefinite
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject, unique_path
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, written_row
from rv3_transfers import using


def context(b, key, n):
    x, y = key.start, key.stop
    a, z = b.site(n)["span"]
    if not only(h for h in b.d.hir["address"] if h[:2] == (a, z) and h[4] == b.owner):
        return
    # The cross-line match has a single arm, an unguarded, whole
    # binding pattern, and the address itself as its scrutinee.
    if z < x:
        leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[6] == 0
                   and h[7] < a < z < x < y < h[0] and h[11:13] == (x, y) and h[-1] == "match")
        if (leg and only(h for h in b.d.hir["leg"] if h[4:6] == leg[4:6]) == leg
                and not any(h[4:6] == leg[4:6] for h in b.d.hir["guard"])
                and only(h for h in b.d.hir["match"] if h == leg[7:11])
                and b.d.source[leg[7]:a].strip() == b"match" and b.d.source[z:x].strip() == b"{"):
            return "single match arm"
        return
    test = only(h for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == (x, y)
                and h[10:12] == (a, z) and h[0] < x < y < a < z == h[1])
    if test:
        loop = only(h for h in b.d.hir["while_pattern"] if h[:2] == (x, y))
        if loop:
            # The desugared else covers the entire while. The loan is
            # created while evaluating its test, before either edge.
            body = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:4] == loop[4:])
            leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:11] == loop[4:]
                       and h[11:15] == test[:4] and h[-1] == "else" and h[:4] == loop[4:])
            if body and leg and not any(k[4] == b.owner and k[0] <= a < z <= k[1]
                                        and k != leg for k in b.d.hir["leg"]):
                return "while binding"
            return
        if only(h for h in b.d.hir["if"] if h[0] < test[0] < z < h[1]):
            return "if binding"
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == (x, y)
                and h[:2] == (a, z) and h[6] < x < y < a < z < h[7])
    if init and only(h for h in b.d.hir["failure"] if h[4:] == init[4:] and z < h[0]):
        return "let-else binding"


def transferred(b, i):
    w = b.events[i]
    p = w["place"]
    l = p["local"]
    v = b.v[l]
    j = using(b, i)
    if (j is None or p["projection"] or not b.root(l) or v["guard_ref"] or not v["ref"]
            or not v.get("pattern") or w["fields"] or w["unsize_slice"] or w["successor"] is not None
            or only(k for k in b.defs[l] if b.events[k]["place"] == p) != i):
        return
    a = b.definition(j)
    if a is None or sole(b, a) != j or not b.reaches(a, j) or not path_to(b, a, j):
        return
    r = b.events[j]
    u = b.events[a]
    n = issued(b, a)
    if (n is None or reference(b, n) != a or u["auto_ref"] or u["fields"] or not includes(b, n, i)
            or r["fields"] or r["place"] != u["place"] or r["type"] != u["type"]
            or not v["ty"] == erased(w["type"]) == erased(r["type"])
            or b.site(n) != b.site(a) or b.site(j) != b.site(i)
            or any(s["macros"] or s["span"] != s["callsite"] for s in (b.site(i), b.site(n)))
            or not b.site(i)["span"] == v["pattern"]["span"] == v["source"]["span"]):
        return
    q = b.events[n]
    shared = q["kind"] == "Shared"
    if (not same_loan(b, q) or q["loan"] is None or q["place"]["local"] == l
            or not shared == v["immutable_ref"] == v["copy_type"] == r["copy_type"]
            or r["k"] != ("Copy" if shared else "Move") or bool(r["move_out"]) == shared
            or any(step == "deref" for step in q["place"]["projection"])):
        return
    return j, a, n


def start(b, n, form):
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    for t in b.participants[l]:
        m = t.m
        label = subject(b, n, m)
        if (not label or m.lane or not dot(b, n, m) or not anchored(b, m)
                or m.symbols[0].partition("@")[0] != label):
            continue
        if form == "while binding":
            if (not check_path(b, n, m, "") or only(k for k in b.users[l] if b.events[k]["k"] in LEND
                    and b.events[k]["place"] == p and written_row(b, k) == m.line) != n):
                continue
        elif not unique_path(b, n, m, ""):
            continue
        if q["kind"] == "Shared":
            hit = clause(t, "", quote(f"The immutable borrow of {label} starts here."),
                         quote(f"{label} borrowed (immutable)."))
        elif mut_required(b, m, p):
            need = "requires mut on " + m.binding.name
            hit = clause(t, "", quote(f"The mutable borrow of {label} starts here ({need})."),
                         quote(f"{label} borrowed (mutable, {need})."))
        else:
            continue
        if hit:
            yield label, hit


def receipt(b, i, n):
    l = b.events[i]["place"]["local"]
    v = b.v[l]
    what = indefinite(v)
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (m.lane or not dot(b, i, m) or not anchored(b, m) or name != key.name
                or m.symbols[0].partition("@")[0] != name or m.line != key.line
                or [key.start, key.stop] != b.site(i)["span"]
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not only(h for h in b.d.hir["definition"] if h[:2] == (key.start, key.stop)
                            and h[4] == b.owner and h[-1] == name)):
            continue
        form = context(b, key, n)
        if not form:
            continue
        found = only(start(b, n, form))
        if not found:
            continue
        label, begin = found
        held = clause(t, "", quote(f"{name} now holds {what}."), quote(f"{name} gets {what}."))
        put = clause(t, "", quote(f"{name} receives {what} to {label}."),
                     quote(f"Store {what} to {label} in {name}."))
        if held and put and check_path(b, i, m, ""):
            yield [begin, held, put], form


def scrutinee_refs(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        chain = transferred(b, i)
        if not chain:
            continue
        j, a, n = chain
        item = only(receipt(b, i, n))
        if item:
            hits, form = item
            ids = [i, j, a] if form == "while binding" else [i, j]
            record(b, ids, hits, "address transferred to " + form, [n, a])
