"""The branch that releases an input of a matched pair of references.

Resolve each Option test against its field of the actual tuple. A loan
can end on the discriminant edge to a fallback, on the real edge of a
false-edge terminator, or after the last payload binding of the arm.
"""
import re

from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_call_ends import continuous
from rv3_link_deref import includes
from rv3_link_o_alternatives import explicit
from rv3_link_o_chaincuts import packed_ref
from rv3_link_o_latches import selection
from rv3_link_o_projections import binding
from rv3_link_o_tempends import checked, match_legs
from rv3_link_o_testends import denotation
from rv3_link_possible import origin
from rv3_link_reused_fields import read
from rv3_observe import only
from rv3_paths import outcomes
from rv3_receipts import inputs


def path(b, n):
    e = b.events[n]
    k = e["at"][0]
    bb = b.blocks[k]
    if (not bb["real"] or bb["cleanup"] or not bb["checked"] or e["imaginary"]
            or tuple(e["successor"]) not in edges(b, e["at"])):
        return
    steps = list(outcomes(b, k))
    if e["at"] == bb["end"] and bb.get("switch"):
        gate = decision(b, k, e["successor"][0])
        if not gate or e["successor"][1]:
            return
        steps.append(gate[0])
    if (1 <= len(steps) <= 2 and all(t[0] == "variant" and t[1] in ("Some", "None")
            and t[4] is not None and selection(b, t) for t in steps)
            and (len(steps) == 1 or steps[0][3] == steps[1][2])):
        return steps


def pair(b, i, tests):
    """Typed pair in source order and the exact switches reading it."""
    value = b.events[tests[0][4]].get("input")
    if not value:
        return
    l = value["local"]
    w = only(b.defs[l])
    if w is None or not b.scratch(l) or not checked(b, b.events[w]["at"][0]):
        return
    s = b.site(w)
    e = b.events[w]
    if (e.get("op") != "Aggregate" or e["place"]["projection"] or e["fields"]
            or e.get("aggregate") != {"kind": "tuple", "arity": 2, "constants": []}
            or s["macros"] or s["lowering"] or s["span"] != s["callsite"]):
        return
    args = inputs(b, w)
    if not args or set(args) != {0, 1}:
        return
    refs = []
    types = []
    via = [w]
    for pos in (0, 1):
        ref = packed_ref(b, w, args[pos])
        if not ref or not ref[2].startswith("&std::option::Option<") or not b.events[args[pos]]["move_out"]:
            return
        u, a, ty = ref
        q = b.events[u]
        if (q["kind"] != "Shared" or q["loan"] is None or q["fields"] or not includes(b, u, w)
                or b.source(u) != "&" + b.root(q["place"]["local"])
                or not all(q[key] == b.raw["loans"][q["loan"]][key] for key in ("kind", "at", "place", "store"))):
            return
        refs.append(u)
        types.append(ty)
        via += [u, a, args[pos]]
    if (i not in refs or b.events[refs[0]]["place"] == b.events[refs[1]]["place"]
            or b.v[l]["ty"] != "(" + ", ".join(types) + ")" or erased(e["type"]) != b.v[l]["ty"]):
        return
    for pos, case in enumerate(tests):
        _, _, k, to, disc = case
        step = decision(b, k, to)
        if not step or step[0] != case or not checked(b, k) or step[1][1] != disc:
            return
        use = step[1][0]
        tag = b.events[disc]
        if (b.events[use]["k"] != "Move" or not b.events[use]["move_out"]
                or tag.get("input") != dict(local=l, projection=[{"field": pos}, "deref"])
                or b.site(disc) != s or not b.reaches(w, disc) or not includes(b, i, disc)
                or not tag.get("variants") or [(v["index"], v["name"], v["tag"], v["arity"]) for v in tag["variants"]]
                != [(0, "None", "0", 0), (1, "Some", "1", 1)]):
            return
        via += step[1]
    return l, refs, types, via


def patterns(b, arms, choices, leg):
    """Distinguish a wildcard reached on one failure from two failures."""
    data = b.d.source
    parts = [data[v[8]:v[9]].decode() for _, v in arms]
    nth = next(j for j, (_, v) in enumerate(arms) if v == leg)
    if len(arms) == 3:
        if (parts[0] == "(None, _)" and re.fullmatch(r"\(Some\(\w+\), None\)", parts[1])
                and re.fullmatch(r"\(Some\(\w+\), Some\(\w+\)\)", parts[2])
                and choices == [("None",), ("Some", "None"), ("Some", "Some")][nth]):
            return True
        return False
    if len(arms) != 2 or parts[1] != "_":
        return False
    if re.fullmatch(r"\(Some\(\w+\), _\)", parts[0]):
        return choices == [("Some",), ("None",)][nth]
    if nth != 1 or choices != ("None", "None"):
        return False
    pat = arms[0][1][8:10]
    rows = sorted(v for v in b.d.hir["or_part"] if v[0] == b.owner and v[4:6] == pat)
    if len(rows) != 2 or rows[0][:2] != rows[1][:2] or [v[2:4] for v in rows] != [(0, 2), (1, 2)]:
        return False
    a, z = rows[0][8:10]
    x, y = rows[1][8:10]
    left = re.fullmatch(r"\(Some\((\w+)\), _\)", data[a:z].decode())
    return (left and (a, y) == pat and data[z:x].strip() == b"|"
            and data[x:y].decode() == f"(_, Some({left[1]}))")


def stub(b, case, dest, leg):
    """Only the executable successor enters this arm."""
    k = case[3]
    u = b.blocks[k]
    other = only(j for j, offset in b.blocks[case[2]]["targets"] if j != k and not offset
                 and (d := decision(b, case[2], j)) and d[0][1] != case[1])
    return (other is not None and u["end"] == [k, 0] and u["real"] and u["checked"] and not u["cleanup"]
            and u["targets"] == [[dest, 0]] and u["checked_targets"] == [[dest, 0], [other, 0]]
            and b.pred[dest, 0] == {(k, 0)} and b.sites[loc([k, 0])]["span"] == list(leg[8:10]))


def endpoint(b, n, tests, leg, l, types):
    e = b.events[n]
    k = e["at"][0]
    last = tests[-1]
    if k == last[2]:
        if (e["at"] == b.blocks[k]["end"] and e["successor"] == [last[3], 0]
                and b.d.source[leg[8]:leg[9]] == b"_"
                and b.sites[loc(e["successor"])]["callsite"] == list(leg[:2])):
            return []
        return
    if e["at"] == b.blocks[k]["end"]:
        if (k == last[3] and e["successor"][1] == 0 and stub(b, last, e["successor"][0], leg)
                and b.site(n)["callsite"] == list(leg[8:10]) and last[1] == "None"):
            return []
        return
    if (k != last[3] and not stub(b, last, k, leg)) or not checked(b, k):
        return
    # The last new binding in the arm is the site of the original
    # scrutinee loans' releases. The new loans are separate operations.
    via = []
    labels = []
    for pos, test in enumerate(tests):
        if test[1] != "Some":
            continue
        p = dict(local=l, projection=[{"field": pos}, "deref", {"downcast": 1}, {"field": 0}])
        u = only(j for j in b.kind["Borrow"] if b.events[j]["place"] == p and b.events[j]["at"][0] == k)
        if u is None or (w := issue_store(b, u)) is None or issued(b, w) != u:
            return
        q = b.events[u]
        slot = q["store"]["local"]
        v = b.v[slot]
        key = b.d.by_definition.get((b.body, *b.site(u)["span"]))
        decl = binding(b, key, slot)
        if (q["kind"] != "Shared" or q["loan"] is not None or q["fields"] != [str(pos), "0"]
                or not decl or decl[5] != "ref" or not v["user"] or v["guard_ref"]
                or v.get("pattern", {}).get("span") != list(leg[8:10]) or not leg[8] < key.start < key.stop < leg[9]
                or v["source"] != b.site(u) or v["ty"] != "&" + types[pos][len("&std::option::Option<"):-1]
                or not includes(b, u, u) or q["at"] != [k, len(via) + 1]):
            return
        labels.append(f"Some({key.name})")
        via.extend([u, w])
    if len(labels) == 1:
        labels.append("None" if len(tests) == 2 else "_")
    if b.d.source[leg[8]:leg[9]].decode() != "(" + ", ".join(labels) + ")":
        return
    if via and b.events[via[-1]]["at"] == e["at"] and b.site(via[-1]) == b.site(n):
        return via


def witnesses(b, n, i, tests, pack):
    l, refs, types, via = pack
    first = b.root(b.events[refs[0]]["place"]["local"])
    choices = tuple(step[1] for step in tests)
    head = (f"When {first} is {choices[0]}, " if len(choices) == 1 else
            f"In the ({choices[0]}, {choices[1]}) arm, ")
    s = b.site(via[0])
    x, y = b.site(i)["span"]
    for t in b.participants[b.events[i]["place"]["local"]]:
        m = t.m
        leg = b.d.legs.get((b.owner, m.lane))
        if (m.role != "dot" or not m.hit or not leg or leg[-1] != "match" or m.line != m.end
                or m.endpoints != (m.handle, None) or m.line != leg[2] or m.line != leg[10]
                or not b.d.on_branch(m) or b.d.stroke_lanes.get(m.id) != m.lane
                or not explicit(b, i, m) or not (label := denotation(b, i, m))):
            continue
        key = m.binding
        if not {(key.start, key.stop), (x+1, y)} <= b.d.tokens.get(m.handle, set()):
            continue
        text = f"the immutable borrow of {label} ends"
        hit = read(t, head, [text + " here."], [text + "."])
        if not hit or leg[4:8] not in b.d.hir["match"] or not leg[4] < s["span"][0] < s["span"][1] < leg[8]:
            continue
        arms = match_legs(b, leg[4:8])
        if ((m.lane, leg) not in arms or not all(v[:4] in b.d.hir["arm"] for _, v in arms)
                or any(b.site(decision(b, *step[2:4])[1][0])["span"] != [leg[4], s["span"][1]] for step in tests)
                or b.d.source[leg[4]:s["span"][0]].strip() != b"match"
                or b.d.source[s["span"][1]:arms[0][1][8]].strip() != b"{"
                or any(b.d.source[v[9]:v[0]].strip() != b"=>" for _, v in arms)
                or not patterns(b, arms, choices, leg)):
            continue
        after = endpoint(b, n, tests, leg, l, types)
        if after is not None:
            yield hit, [*via, *after]


def run(b):
    if not b.d.hir["match"]:
        return
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if (b.reasons[n] or b.rows[n]["rule"] or e["loan"] is None or e["place"]["projection"]
                or not b.root(e["place"]["local"]) or not (tests := path(b, n))):
            continue
        i = only(j for j in b.kind["Borrow"] if b.events[j]["loan"] == e["loan"])
        if i is None or not continuous(b, i, n) or not (src := origin(b, i, n)):
            continue
        pack = pair(b, i, tests)
        if pack and (m := only(witnesses(b, n, i, tests, pack))):
            hit, via = m
            b.record([n], [hit], "matched tuple input released on the selected arm",
                     via=list(dict.fromkeys([*src, *via])),
                     rows={b.by_target[hit[0]].m.line: "selected pattern of the matched tuple"})
