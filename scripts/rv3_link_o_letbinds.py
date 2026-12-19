"""Loan ends at the payload binding on success of a let-else.

The upper row contains the binding and test. The success lane has
its dot on the lower row, where the whole declaration finishes.
Check both branches and the actual data flow through the scrutinee.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import qualifier
from rv3_link_branch_ends import decision, names
from rv3_link_call_ends import continuous
from rv3_link_issuance import reference
from rv3_link_o_dereferencing import receiver
from rv3_link_o_fallthrough import source, surrounds
from rv3_link_o_testends import denotation, describes, extraction
from rv3_link_payloads import agreement
from rv3_link_possible import distinct, origin
from rv3_observe import only, quote
from rv3_paths import check_path, outcomes


def input_loan(b, test, i, a):
    path = source(b, test)
    if path == [i, a]:
        return path
    if not path or len(path) != 1 or b.events[test]["input"]["projection"]:
        return
    r, = path
    c = call(b, r)
    if (not c or c.result != r or c.block.get("call_source") != "Normal"
            or c.site["macros"] or c.site["lowering"] or not c.written
            or c.written[-2:] != (1, "method") or set(c.args) != {1}):
        return
    u = c.args[1]
    arg = b.events[u]
    w = b.definition(u)
    if (w is None or sole(b, w) != u or arg["k"] != "Move" or not arg["move_out"]
            or arg["place"]["projection"] or not arg["copy_type"] or arg["type"] != b.events[w]["type"]):
        return
    if c.block["callee"] == "std::option::Option::<T>::as_ref" and w == a:
        return [i, a, u, r]
    if c.block["callee"] != "core::slice::<impl [T]>::first":
        return
    # v.first() passes a reborrow of the Deref result, not &v itself.
    j = issued(b, w)
    if (j is None or reference(b, j) != w or b.events[j]["kind"] != "Shared" or b.site(j) != b.site(i)):
        return
    p = b.events[j]["place"]
    d = only(b.defs[p["local"]])
    if (p["projection"] == ["deref"] and d is not None and b.reaches(d, j) and b.site(d) == c.site
            and (recv := receiver(b, d)) and recv.first == i and recv.store == a and not recv.mutable):
        return [i, a, recv.moved, d, j, w, u, r]


def trace(b, n, i, a, f, cases):
    case = cases[-1]
    if case[:2] != ("variant", "Some"):
        return
    via = []
    for part in cases:
        step = decision(b, *part[2:4])
        if not step or step[0] != part:
            return
        via.extend(step[1])
    sw, test = via[-2:]
    init = only(h for h in b.d.hir["initializer"] if h[4:] == f[4:])
    if (not init or init[:2] != tuple(b.site(test)["span"]) or f[10:12] != tuple(b.site(sw)["span"])
            or not f[11] <= init[0] < init[1] <= f[0]
            or not (start := input_loan(b, test, i, a))
            or not (taken := extraction(b, n, f[10:12], case))):
        return
    orig, yes = case[2:4]
    block = b.blocks[orig]
    other = only(j for j in b.kind["LoanEnd"]
                 if b.events[j]["at"] == block["end"] and edge_matches(b, i, j))
    if other is None:
        return
    no = b.events[other]["successor"][0]
    k = b.events[n]["at"][0]
    hop = b.blocks[yes]
    if (len({orig, yes, no, k}) != 4 or b.events[other]["imaginary"]
            or b.events[other]["successor"] != [no, 0]
            or block["checked_targets"] != block["targets"] or block["targets"] != [[yes, 0], [no, 0]]
            or not (fail := decision(b, orig, no)) or fail[0][:2] != ("variant", "None")
            or fail[1] != [sw, test] or hop["end"] != [yes, 0] or hop["targets"] != [[k, 0]]
            or hop["checked_targets"] != [[k, 0], [no, 0]] or b.pred[k, 0] != {(yes, 0)}
            or any(not b.blocks[z]["real"] or b.blocks[z]["cleanup"] for z in (orig, yes, no, k))):
        return
    return [*start, *via, other, *taken]


def parents(b, parts, cases):
    # Every Boolean outer choice must be this arm of this written test.
    tests = [v for v in cases[:-1] if v[0] == "bool"]
    if len(parts) != len(tests):
        return False
    for token, case in zip(parts, tests, strict=True):
        leg = b.d.legs.get((b.owner, token))
        h = only(h for h in b.d.hir["leg"] if h[4] == b.owner and f"{h[5]}.{h[6]}" == token)
        if (not leg or not h or h[:4] + h[7:] != leg or leg[-1] != ("if" if case[1] else "else")
                or any(tuple(b.site(j)["span"]) != leg[8:10] for j in decision(b, *case[2:4])[1])):
            return False
    return True


def dots(b, n, i, f, cases):
    for t in b.participants[b.events[i]["place"]["local"]]:
        m = t.m
        path = (m.lane or "").split("/")
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end or m.line != f[9]
                or path[-1] != str(f[5]) + ".1" or b.d.stroke_lanes.get(m.id) != m.lane
                or (b.owner, path[-1]) in b.d.legs or not surrounds(b, path[:-1], f[6:8])
                or not parents(b, path[:-1], cases) or not (label := denotation(b, i, m))):
            continue
        effect = "[Tt]he " + quote("immutable borrow of " + label + " ends")
        hit = t.match(effect + quote(" here."), effect + quote("."), context=qualifier(b, n))
        head = agreement(t, hit)
        if (head and describes(b, cases, head, "pattern binding") and check_path(b, n, m, head)
                and distinct(b, i, n, m, head, "")):
            yield hit


def run(b):
    if not b.d.hir["failure"]:
        return
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        k, j = e["at"]
        if (b.rows[n]["rule"] or b.reasons[n] or e["loan"] is None or e["imaginary"]
                or e["successor"] != [k, j+1] or edges(b, e["at"]) != [(k, j+1)]
                or not b.root(e["place"]["local"]) or b.site(n)["macros"] or b.site(n)["lowering"]
                or b.site(n)["span"] != b.site(n)["callsite"]):
            continue
        x, y = b.site(n)["span"]
        f = only(h for h in b.d.hir["failure"] if h[4] == b.owner and h[10] <= x < y <= h[11])
        if (not f or not only(h for h in b.d.hir["let"] if h == f[6:])
                or f[8] >= f[9] or b.d.source[f[1]:f[7]] != b";" or not (cases := outcomes(b, k))):
            continue
        i = only(z for z in b.kind["Borrow"] if b.events[z]["loan"] == e["loan"])
        if (i is None or b.events[i]["kind"] != "Shared" or not (pair := origin(b, i, n))
                or reference(b, i) != pair[1] or not continuous(b, i, n)
                or "" not in names(b, i, n) or not (via := trace(b, n, i, pair[1], f, cases))):
            continue
        hit = only(dots(b, n, i, f, cases))
        if hit:
            b.record([n], [hit], "loan ends in successful let-else binding", via=via,
                     rows={f[9]: "end of successful let-else declaration"})
