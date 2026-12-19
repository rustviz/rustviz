"""Two ref alternatives into different fields of an Option pair.

Check each BorrowSet entry against its own discriminant and HIR
definition. The holder is one MIR local, with a different writer
in each alternative. Only a joined region exit with both histories
licenses a possible end.
"""
from rv3_borrows import issued, issue_store
from rv3_boundaries import edges
from rv3_contact import column, field_at, on_site
from rv3_inventory import region_points
from rv3_link_branch_ends import decision
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_possible import histories, origin
from rv3_link_variants import unchanged
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_transfers import payload


def source(b, key, span):
    """A resolved use in the tested expression, initializer or scrutinee."""
    x, y = span
    ranges = [h[10:12] for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == (x, y)]
    if not ranges:
        ranges = [(y, h[1]) for h in b.d.hir["let"] if h[4:6] == (x, y)]
    if not ranges:
        ranges = [(h[0], x) for h in b.d.hir["match"] if h[0] < x < y < h[1]]
    if not (r := only(ranges)):
        return
    return only(h for h in b.d.hir["use"] if h[4] == b.owner and r[0] <= h[0] < h[1] <= r[1]
                and h[5:7] == (key.start, key.stop) and h[-1] == key.name)


def choose(b, i):
    q = b.events[i]
    p, dst = q["place"], q["store"]
    l, k = p["local"], dst["local"]
    w, v = b.v[k], b.v[l]
    mutable = q["kind"] == "Mut { kind: Default }"
    pat = w.get("pattern")
    site = b.site(i)
    debug = only(h for h in w.get("names", ()) if h["place"] == dst)
    if (not debug or debug["name"] != b.root(k) or debug["source"] != w["source"]
            or q["loan"] is None or not b.root(k) or not b.root(l) or dst["projection"]
            or not w["user"] or w["guard_ref"] or v["guard_ref"] or not w["ref"]
            or v["ty"] != "(std::option::Option<std::string::String>, std::option::Option<std::string::String>)"
            or v.get("product_fields") != 2 or not pat or pat["macros"] or pat["callsite"] != pat["span"]
            or not mutable and q["kind"] != "Shared" or w["immutable_ref"] == mutable
            or w["ty"] != ("&mut " if mutable else "&") + "std::string::String"
            or site["span"] != site["callsite"] or site["macros"] or site["lowering"]):
        return
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or b.events[a]["auto_ref"] or b.site(a) != site
            or only(b.peers(q["at"], LEND)) != i or b.events[a]["successor"] is not None
            or "activate" in b.raw["loans"][q["loan"]] or contrary(b, i)
            or tuple(q["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
        return
    pick = payload(b, i)
    if not pick:
        return
    case, pos, variant, field, rest = pick
    if (pos != 1 or rest or variant["name"] != "Some" or variant["arity"] != 1 or field
            or variant["index"] != 1 or variant["tag"] != "1" or variant["parts"] != [p]):
        return
    h = p["projection"][0]
    f = h.get("field") if isinstance(h, dict) else None
    if (f not in (0, 1) or p["projection"] != [{"field": f}, {"downcast": 1}, {"field": 0}]
            or q["fields"] != [str(f), "0"] or not unchanged(b, case[4], i)):
        return
    via = [a]
    tests = outcomes(b, q["at"][0])
    for test in tests:
        proof = decision(b, *test[2:4])
        bb = b.blocks[test[2]]
        child = b.blocks[test[3]]
        if (not proof or proof[0] != test or not bb["real"] or bb["cleanup"]
                or [test[3], 0] not in bb["checked_targets"] or [test[3], 0] not in bb["targets"]
                or test[3] in bb["invalid"] or not child["real"] or child["cleanup"]):
            return
        via.extend(proof[1])
    x, y = site["span"]
    d = only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[-1] == b.root(k)
             and pat["span"][0] <= x < h[0] < h[1] == y <= pat["span"][1])
    if not d or not only(h for h in b.d.hir["binding"] if h[:2] == d[:2]
                         and h[4:] == (d[-1], "mutref" if mutable else "ref")):
        return
    return f, case, d, via


def prefix(t, long, short, heading, size=1):
    """Require one occurrence in each style, with the exact same condition."""
    hit = t.match(quote(long), quote(short), context=lambda m, seq, j, w: seq[j][0] == heading)
    if not hit:
        return
    for seq, (j, _) in zip(t.words, hit[1:], strict=True):
        if len(seq) != size or seq.count(seq[j]) != 1 or seq[j][0] != heading:
            return
    return hit


def placed(b, n, m, role):
    return (m.hit and m.role == role and m.line == m.end and on_site(b, n, m)
            and m.lane == b.d.stroke_lanes.get(m.id, "") and b.d.on_branch(m))


def receipt(b, i, key, dest, field, heading, article, kind):
    for t in b.lines[written_row(b, i)]:
        m = t.m
        if (not placed(b, i, m, "arrow") or not check_path(b, i, m, heading)
                or len(m.endpoints) != 2 or b.binding(m, m.endpoints[0]) != key
                or b.binding(m, m.endpoints[1]) != dest
                or column(b, dest.local, m, 1) != dest.name
                or column(b, key.local, m, 0, field=True) != field):
            continue
        value = "the String in " + field
        hit = prefix(t, f"{dest.name} receives {article} reference to {value}.",
                     f"{value} borrowed for {dest.name} ({kind}).", heading)
        if not hit:
            continue
        for u in b.participants[dest.local]:
            r = u.m
            if (not placed(b, i, r, "dot") or not check_path(b, i, r, heading)
                    or r.endpoints != (m.endpoints[1], None) or r.binding != dest
                    or column(b, dest.local, r) != dest.name):
                continue
            hold = prefix(u, f"{dest.name} now holds {article} reference.",
                          f"{dest.name} gets {article} reference.", heading, size=2)
            if hold:
                yield hit, hold, m.endpoints[0]


def path(cases):
    names = tuple(c[1] for c in cases if c[0] == "variant")
    if len(names) == len(cases):
        return {
            ("Some",): "When Rust matches Some, ",
            ("None", "Some"): "When matching None then Some, ",
            ("Some", "None"): "When matching Some then None, ",
            ("Some", "Some"): "When both tests match Some, ",
            ("Some", "None", "Some"): "When matching Some and matching None and matching Some, ",
        }.get(names)


def ending(b, i, key, handle, part, name, kind):
    q = b.events[i]
    exits = [j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == q["loan"]]
    if len(exits) != 1:
        return
    for j in exits:
        e = b.events[j]
        if (e["place"] != q["place"] or e["imaginary"]
                or edges(b, e["at"]) != [tuple(e["successor"])]
                or not origin(b, i, j) or not histories(b, i, j)):
            continue
        if only(n for n in b.kind["LoanEnd"] if b.events[n]["place"] == e["place"]
                     and written_row(b, n) == written_row(b, j)) != j:
            continue
        for t in b.participants[key.local]:
            m = t.m
            if (not placed(b, j, m, "dot") or m.binding != key or m.endpoints != (handle, None)
                    or column(b, key.local, m, field=True) != part or not check_path(b, j, m, "")):
                continue
            what = f"possible {kind} borrow of the String in {part} created for {name}"
            hit = prefix(t, f"The checker stops tracking a {what} here.", f"A {what} ends.", "")
            if hit:
                yield j, hit


def read(b, left, right):
    a, c = choose(b, left), choose(b, right)
    if not a or not c or (a[0], c[0]) != (0, 1):
        return
    q, r = b.events[left], b.events[right]
    l, k = q["place"]["local"], q["store"]["local"]
    w = b.v[k]
    if (r["place"]["local"] != l or q["store"] != r["store"] or q["kind"] != r["kind"]
            or q["loan"] == r["loan"] or q["region"] == r["region"] or a[2][:2] == c[2][:2]
            or w["source"] != b.site(left) or set(b.defs[k]) != {a[3][0], c[3][0]}):
        return
    key = only({m.m.binding for m in b.participants[l] if binding(b, m.m.binding, l)})
    dest = only({m.m.binding for m in b.participants[k] if binding(b, m.m.binding, k)})
    if (not key or not dest or (dest.start, dest.stop) != a[2][:2]
            or not source(b, key, w["pattern"]["span"])
            or not w["immutable_ref"] and not only(h for h in b.d.hir["editable"]
                                                   if h[:2] == (key.start, key.stop) and h[-1])):
        return
    lhs, rhs = [outcomes(b, e["at"][0]) for e in (q, r)]
    # The selecting Some test of field zero must be the same branch
    # that sent the other alternative to its field-one test on None.
    split = only(t for t in rhs if t[1] == "None" and t[2] == a[1][2] and t[4] == a[1][4])
    if (not split or split[3] == a[1][3] or lhs[:lhs.index(a[1])] != rhs[:rhs.index(split)]
            or rhs.index(split) >= rhs.index(c[1]) or not path(lhs) or not path(rhs)):
        return
    article = "an immutable" if w["immutable_ref"] else "a mutable"
    kind = article.split()[1]
    rows = []
    for i, (f, _, _, via), tests in ((left, a, lhs), (right, c, rhs)):
        bound = (key.start, key.stop)
        place = ":" + str(f) + "."
        if (field_at(b.d.members[key], (f,)) != str(f)
                or not only(r for r in b.d.hir["case"] if r[:2] == bound
                            and r[4:] == (b.owner, place, 1, "Some", 1, 0))
                or not only(r for r in b.d.hir["payload"] if r[:2] == bound
                            and r[4:] == (b.owner, place, 1, 0, 0))):
            return
        part = key.name + "." + str(f)
        proof = only(receipt(b, i, key, dest, part, path(tests), article, kind))
        if not proof:
            return
        arrow, hold, handle = proof
        end = only(ending(b, i, key, handle, part, dest.name, kind))
        if not end:
            return
        rows.append((i, arrow, hold, *end))
    u, v = (b.events[row[3]] for row in rows)
    if (u["at"] == v["at"] and u["successor"] == v["successor"]
            and rows[0][2][0] == rows[1][2][0] and rows[0][2] != rows[1][2]
            and rows[0][1][0] != rows[1][1][0] and rows[0][4][0] != rows[1][4][0]):
        return rows, [*a[3], *c[3]]


def run(b):
    for i in b.kind["Borrow"]:
        q = b.events[i]
        if (q["fields"] != ["0", "0"] or q["loan"] is None or b.rows[i]["rule"] or b.reasons[i]):
            continue
        k = q["store"]["local"]
        if len(b.defs[k]) != 2:
            continue
        j = only(n for n in b.kind["Borrow"] if n != i and b.events[n]["store"] == q["store"])
        if j is None or b.rows[j]["rule"] or b.reasons[j]:
            continue
        proof = read(b, i, j)
        if not proof:
            continue
        rows, via = proof
        for n, arrow, hold, end, hit in rows:
            b.record([n], [arrow, hold], "selected Option field lent by an or-pattern", via=[*via, end])
            if not b.reasons[end] and not b.rows[end]["rule"] and b.reasons[n]:
                b.record([end], [hit, arrow, hold], "possible end for a joined or-pattern field", via=[n, *via])
