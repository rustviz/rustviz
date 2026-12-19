"""A loop yields a product to a destructuring assignment.

Look for the preparation at the break, and the receipt at completion of
the loop expression. MIR attributes the intervening stores to the LHS.
"""
from bisect import bisect_right

from rv3_calls import call
from rv3_contact import access_name, anchors, lane, on_site, qualifier
from rv3_link_arguments import writer
from rv3_link_destructure import alternatives, landing, staging
from rv3_link_nested import ordinary
from rv3_literals import staged, written
from rv3_observe import READS, only, quote
from rv3_transfers import noncopy


def slot(q, e):
    s = q.shape
    p = e["place"]
    if e.get("op") != "Use" or p["local"] != q.local:
        return
    for i in range(s["arity"]):
        if s["kind"] == "array":
            proj = [dict(constant_index=dict(from_end=False, min_length=s["arity"], offset=i))]
            fields = []
        else:
            proj = [dict(field=i)]
            fields = [s["fields"][i] if s["kind"] == "struct" else str(i)]
        if p["projection"] == proj and e["fields"] == fields:
            return i


def yielded(b, goal):
    init = goal.initializer
    h = b.d.hir
    loop = only(r for r in h["cycle"] if r[4] == b.owner and r[:4] == init[:4])
    if not loop or init[2] == init[3] or init[1] != init[7] or init[3] != init[9]:
        return
    jump = only(r for r in h["jump"] if r[4] == b.owner and r[6:] == (loop[5], "break"))
    if (not jump or jump[:4] + loop[:4] not in h["exits"]
            or bisect_right(b.d.offs, loop[1] - 1) != loop[3]):
        return
    read = b.events[goal.read]
    l = read["place"]["local"]
    j = only(b.defs[l])
    v = b.v[l]
    if j is None or not v["source"]["span"] == v["source"]["callsite"] == list(loop[:2]):
        return
    q = written(b, j)
    a, z = b.site(j)["span"]
    if (not q or not loop[6] <= jump[0] < a < z == jump[1] < loop[7]
            or b.site(j)["callsite"] != [a, z] or b.site(j)["line"] != jump[2]
            or not loop[2] < jump[2] == jump[3] < loop[3]):
        return
    pos = slot(q, read)
    if (pos not in q.operands or not noncopy(b.events[q.operands[pos]])
            or b.events[q.operands[pos]]["type"] != read["type"]):
        return
    # Each hidden pattern binding reads one disjoint part. Array reads
    # must be fixed, forward indices with the exact length bound.
    uses = {n: slot(q, b.events[n]) for n in b.users[l] if b.events[n]["k"] in READS}
    if (None in uses.values() or len(set(uses.values())) != len(uses)
            or uses.get(goal.read) != pos):
        return
    # A wildcard can leave another identically typed result to be
    # destroyed. Never attribute that undisturbed field to this binding.
    if any(not drop["cleanup"] and drop["place"] == read["place"] for drop in b.raw["runtime"]):
        return
    if q.shape["kind"] == "array":
        order = sorted(uses, key=lambda n: b.site(n)["span"])
        if [uses[n] for n in order] != list(range(q.shape["arity"])):
            return

    def sibling(n):
        other = uses.get(n)
        return (other in q.operands and other != pos and noncopy(b.events[n])
                and b.events[n]["type"] == b.events[q.operands[other]]["type"])

    if alternatives(b, l, goal.read, [j], sibling=sibling):
        return q, pos


def prepared(b, q, pos, name, end):
    into = q.operands[pos]
    i = writer(b, into, q.members[pos])
    c = i is not None and call(b, i)
    if not ordinary(b, c) or c.result != i:
        return
    t = only(t for t in b.participants[end.m.binding.local] if t.m.binding == end.m.binding
             and t.m.role == "dot" and t.m.column == name and t.m.handle == end.m.handle
             and t.m.endpoints == (t.m.handle, None) and t.m.end == t.m.line
             and on_site(b, i, t.m) and on_site(b, into, t.m))
    if not t:
        return
    fn = c.target()
    hit = t.match([quote(f"This prepares the result of {fn} in a temporary."),
                   quote(f"The assignment to {name} uses that value.")],
                  quote(f"The result of {fn} prepared in a temporary for {name}."), context=qualifier(b, i))
    if hit and not any(seq[k][0] for seq, (k, _) in zip(t.words, hit[1:], strict=True)):
        return [i, into], [hit], f"the result of {fn}", ""


def proof(b, goal, q, pos, end, name):
    if source := staged(b, q, pos):
        if writer(b, source[2], q.members[pos]) != source[1]:
            return
        route = staging(b, q, pos, goal, [goal], end, name, conditional=False)
        if not route:
            return
        ids, hits = route
        heads = [b.by_target[k].words[0][a[0]][0] for k, a, _ in hits[:2]]
        src = b.root(b.events[ids[0]]["place"]["local"])
        if not src or heads[0] != heads[1]:
            return
        ids, hits, phrase, path = ids, hits[:2], f"the value moved from {src}", heads[0]
    else:
        start = prepared(b, q, pos, name, end)
        if not start:
            return
        ids, hits, phrase, path = start
    # The receipt can inherit a condition from the ownership clause.
    got = end.match([quote(f"{name} now owns a String."), quote(f"{name} receives {phrase}.")],
                    [quote(f"{name} owns a String."), quote(f"Store {phrase} in {name}.")],
                    context=qualifier(b, goal.final))
    if got and all(seq[k][0] == path for seq, (k, _) in zip(end.words, got[1:], strict=True)):
        return [*ids, *goal.steps], [*hits, got]


def break_products(b):
    for n in b.kind["Assignment"]:
        e = b.events[n]
        if e["type"] != "std::string::String" or not b.v[e["place"]["local"]].get("lhs"):
            continue
        goal = landing(b, n)
        if not goal or not (item := yielded(b, goal)):
            continue
        p = b.events[goal.final]["place"]
        row = goal.initializer[3]
        if p["projection"] or any(k != goal.final and b.events[k]["place"] == p
                and goal.initializer[6] <= b.site(k)["span"][0] < goal.initializer[7]
                for k in b.defs[p["local"]]):
            continue
        for t, name in anchors(b, p["local"]):
            m = t.m
            if (m.endpoints != (m.handle, None) or m.line != row or m.end != row
                    or not lane(b, goal.final, m) or access_name(b, goal.final, m) != name):
                continue
            pair = proof(b, goal, *item, t, name)
            if pair:
                b.record(*pair, "loop result through a destructuring assignment", via=[item[0].event],
                         rows={row: "completion of loop yielding this pattern input"})
                break
