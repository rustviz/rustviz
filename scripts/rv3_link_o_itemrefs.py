"""A for pattern takes a reference into the item returned by next.

Follow the selected Some payload through the dereference and any one
tuple projection to the pattern binding. An earlier mutable borrow is
compatible only when it takes the other field of that same tuple.
"""
from rv3_borrows import erased, issue_store, issued
from rv3_contact import anchors
from rv3_link_branch_ends import decision
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_link_o_guardfallback import checked
from rv3_link_o_projections import binding
from rv3_link_reused_fields import read
from rv3_link_updates import dot
from rv3_observe import READS, only
from rv3_paths import check_path, loop_result, outcomes
from rv3_transfers import tuple_fields


def iterations(b, cases):
    """One successful next, possibly after other loops were exhausted."""
    support = []
    end = 0
    for pos, case in enumerate(cases):
        final = pos + 1 == len(cases)
        _, title, k, dest, tag = case
        result = loop_result(b, case)
        if (title != ("Some" if final else "None") or result is None
                or not checked(b, dest) or not (step := decision(b, k, dest)) or step[0] != case):
            return
        e = b.events[result]
        block = e["at"][0]
        u = b.blocks[block]
        v = b.blocks[k]
        invalid = v.get("otherwise")
        if (not v["real"] or not v["checked"] or v["cleanup"] or v.get("invalid") != [invalid]
                or invalid is None or invalid == dest or not checked(b, invalid) or b.blocks[invalid]["targets"]
                or len(v["switch"]) != 2 or [label for label, _ in v["switch"]] != ["0", "1"]
                or v["switch"][int(final)][1] != dest or len(set(to for _, to in v["switch"]) | {invalid}) != 3):
            return
        site = b.site(result)
        a, z = site["callsite"]
        if (not checked(b, block) or u["targets"] != u["checked_targets"] or v["targets"] != v["checked_targets"]
                or e["callee"] != "std::iter::Iterator::next" or u["callee"] != e["callee"]
                or e["op"] != "Call" or e["arity"] != 1 or e["place"] != b.events[tag]["input"]
                or e["successor"] != [k, 0] or b.pred.get((k, 0)) != {tuple(e["at"])}
                or b.pred.get((dest, 0)) != {tuple(v["end"])}
                or site["macros"] or b.site(tag) != site or not end <= a < z
                or not only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:2] == (a, z))):
            return
        end = z
        support.extend([result, *step[1]])
        if final:
            return result, support


def item(b, result, shared):
    e = b.events[result]
    ty = b.v[e["place"]["local"]]["ty"]
    prefix = "std::option::Option<&" + ("" if shared else "mut ")
    j = only(b.peers(e["at"], READS))
    if (j is None or not ty.startswith(prefix) or not ty.endswith(">") or erased(e["type"]) != ty):
        return
    part = ty[len(prefix):-1]
    m = b.events[j]
    w = b.definition(j)
    if w is None or (r := only(b.peers(b.events[w]["at"], "Reservation"))) is None:
        return
    q = b.events[r]
    iterator = "Iter" if shared else "IterMut"
    inp = f"&mut std::slice::{iterator}<'_, {part}>"
    if (m["k"] == "Move" and m["move_out"] and not m["copy_type"] and m["op"] == "Call" and m["ordinal"] == 1
            and m["type"] == b.events[w]["type"] and erased(m["type"]) == inp and b.site(j) == b.site(result)
            and m["place"] == q["store"] and reference(b, r) == w and b.events[w]["auto_ref"]
            and q["loan"] is not None and b.raw["loans"][q["loan"]].get("activate") == e["at"]):
        return part, [r, w, j]


def field(b, n, result, part, shared):
    q = b.events[n]
    a = issue_store(b, n)
    if (a is None or issued(b, a) != n or q["store"]["projection"] or not includes(b, n, n)
            or shared != (q["loan"] is None) or shared != (q["kind"] == "Shared")
            or shared and any(r["at"] == q["at"] for r in b.raw["loans"])
            or not shared and b.raw["loans"][q["loan"]].get("activate")):
        return
    l = q["store"]["local"]
    v = b.v[l]
    w = b.events[a]
    p = q["place"]
    prefix = [dict(downcast=1), dict(field=0), "deref"]
    if (not v["user"] or v["guard_ref"] or not b.root(l) or only(b.defs[l]) != a
            or w["auto_ref"] or w["fields"] or w["successor"] is not None or w["unsize_slice"]
            or b.site(a) != v["source"] or b.site(n) != b.site(a)
            or p["local"] != b.events[result]["place"]["local"] or p["projection"][:3] != prefix):
        return
    extra = p["projection"][3:]
    coord = None
    desc = "the value behind the iterator item"
    if extra:
        if len(extra) != 1 or extra[0] not in ({"field": 0}, {"field": 1}) or not (pair := tuple_fields(part)):
            return
        coord = extra[0]["field"]
        part = pair[coord]
        desc = ("the second field of " if coord else "the first field of ") + desc
    if (q["fields"] == (["0"] if coord is None else ["0", str(coord)])
            and v["ty"] == ("&" if shared else "&mut ") + part):
        return a, coord, desc


def exact_pattern(b, n, result, key, coord, shared, m):
    l = b.events[n]["store"]["local"]
    v = b.v[l]
    pat = v["pattern"]
    site = v["source"]
    call = b.site(result)
    h = binding(b, key, l)
    if (not h or h[-1] != ("ref" if shared else "mutref") or site["macros"] or site["lowering"]
            or site["callsite"] != site["span"] or not pat or pat["macros"] or pat["callsite"] != call["callsite"]
            or pat["lowering"] != ["Desugaring(ForLoop)"] or site["span"][1] != key.stop
            or only(v["names"]) != dict(name=key.name, place=b.events[n]["store"], source=site)):
        return
    d = b.d
    x, y = pat["span"]
    a, z = pat["callsite"]
    if not a < x <= site["span"][0] <= key.start < key.stop <= y < call["span"][0] < call["span"][1] < z:
        return
    if coord is None:
        if not shared or d.source[x:key.start] != b"&ref " or key.stop != y or site["span"][0] != x + 1:
            return
    else:
        if (site["span"][0] != key.start or d.source[x:x+1] != b"(" or d.source[y-1:y] != b")"
                or d.source[x:y].count(b",") != 1):
            return
        gap = d.source.index(b",", x, y)
        left, right = (x + 1, gap) if coord == 0 else (gap + 1, y - 1)
        if (not left <= key.start < key.stop <= right or d.source[left:key.start].strip()
                or d.source[key.stop:right].strip()):
            return
    token = key.start, key.stop
    tokens = d.tokens[m.handle]
    return (d.source[slice(*token)].decode() == key.name
            and (token in tokens or any(u[:2] in tokens and u[4:7] == (b.owner, *token) and u[-1] == key.name
                                        and call["span"][1] < u[0] < u[1] < z for u in d.hir["use"])))


def receipts(b, n, result, a, coord, desc, shared):
    l = b.events[n]["store"]["local"]
    adj = "immutable" if shared else "mutable"
    text = "an immutable reference" if shared else "a mutable reference"
    for t, name in anchors(b, l):
        m = t.m
        if (not m.hit or not dot(b, n, m) or m.lane or b.d.stroke_lanes.get(m.id) or not t.words[0]
                or m.symbols[0].partition("@")[0] != m.column or not m.binding or m.binding.name != name
                or not exact_pattern(b, n, result, m.binding, coord, shared, m)):
            continue
        from rv3_link_o_redeclarations import declared_action
        t = declared_action(b, t, 2, l)
        if not t:
            continue
        head = t.words[0][0][0]
        if (head and head != "On this path, " and check_path(b, n, m, head) and check_path(b, a, m, head)
                and (hit := read(t, head, [f"{name} now holds {text}.", f"{name} gets {text} to {desc}."],
                                 [f"{name} gets {text}.", f"{name} borrows {desc} ({adj})."]))):
            yield hit


def run(b):
    for n in b.kind["Borrow"]:
        q = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or q["place"]["projection"][:3] !=
                [dict(downcast=1), dict(field=0), "deref"]):
            continue
        cases = outcomes(b, q["at"][0])
        if not cases or cases[-1][3] != q["at"][0] or not (proof := iterations(b, cases)):
            continue
        result, path = proof
        shared = q["kind"] == "Shared"
        source = item(b, result, shared)
        if not source or not (direct := field(b, n, result, source[0], shared)):
            continue
        a, coord, desc = direct
        other = []

        def sibling(j):
            if coord is None or b.events[j]["k"] != "Borrow" or b.events[j]["at"][0] != q["at"][0]:
                return False
            pair = field(b, j, result, source[0], shared)
            if pair and pair[1] == 1 - coord and pair[0] != a:
                other.extend([j, pair[0]])
                return True
            return False

        if not b._reaches(result, n, sibling=sibling):
            continue
        hit = only(receipts(b, n, result, a, coord, desc, shared))
        if hit:
            b.record([n], [hit], "for pattern borrows the selected part of the iterator item",
                     via=[*source[1], *path, *other, a])
