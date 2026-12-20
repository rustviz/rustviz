"""Receipts for variant constructors and fresh replacements on call glyphs.

A path used as a constructor may be an import. Recover the variant
from the executed MIR aggregate and verify the parameter's case and
payload separately. A qualified replace call instead has an exact
library signature and an output of the same type as argument two.
"""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_link_arguments import receipt
from rv3_link_constructed import product_name, supplied
from rv3_link_nested import endpoint, ordinary
from rv3_link_patterns import path_to
from rv3_observe import only, quote
from rv3_receipts import inputs
from rv3_transfers import noncopy


def variant(b, shape, owner, span):
    # Case indices and field numbers belong to this exact binding.
    start, stop = span
    case = only(h for h in b.d.hir["case"] if h[4:7] == (owner, ":", shape["variant"])
                and start <= h[0] < h[1] <= stop)
    if (not case or case[7:] != (shape["name"], shape["arity"], int(shape["destructor"]))
            or not only(h for h in b.d.hir["definition"] if h[4] == owner and h[:2] == case[:2])):
        return
    fields = [h[7:] for h in b.d.hir["payload"] if h[:7] == case[:7]]
    return (len(fields) == shape["arity"]
            and set(fields) == {(j, j) for j in range(shape["arity"])})


def literal(b, i, s):
    if (s["arity"] != 1 or s["constants"] != [0] or s["fields"] != ["0"]
            or inputs(b, i) != {}):
        return
    app = only(b.applications.get(tuple(b.site(i)["span"]), ()))
    if (not app or app[-2:] != (1, "call") or not app[0] == app[6] < app[7] < app[1]
            or app[2] != app[3]):
        return
    arg = only(h for h in b.d.hir["argument"] if h[4:6] == app[4:6])
    return (arg and arg[6] == 0 and app[7] < arg[0] < arg[1] < app[1]
            and only(h for h in b.d.hir["literal"] if h[:5] == arg[:5]))


def imported(b, c):
    callee = only(x for x in b.d.bodies.values() if x["name"] == c.block["callee"])
    if (not callee or c.target() != callee["name"] or not b.events[c.result]["unit"]
            or len(c.args) < 2 or sum(v["arg"] for v in callee["vars"]) != c.written[-2]):
        return
    group = []
    for pos in range(1, c.written[-2] + 1):
        v = callee["vars"][pos]
        arg = c.argument(pos - 1)
        if (not v["arg"] or not arg or list(arg[:2]) != c.block["arguments"][pos - 1]["span"]
                or not only(h for h in b.d.hir["parameter"] if h[4:] == (callee["body"], pos - 1)
                            and list(h[:2]) == v["source"]["span"])):
            return
        j = c.args.get(pos)
        if j is None:
            if v["ty"] != "bool" or not only(h for h in b.d.hir["literal"] if h[:5] == arg[:5]):
                return
            continue
        i = b.definition(j)
        if i is None:
            return
        w = b.events[i]
        s = w.get("aggregate")
        if (not s or s["kind"] != "enum" or not s["destructor"] or not w["repr"]["glue"]
                or not v["needs_drop"] or v["copy_type"] or v["ref"] or w["type"] != v["ty"]
                or not only(a for a in v["names"] if a["place"] == dict(local=pos, projection=[]))
                or s["adt"] != v["ty"] or not literal(b, i, s)
                or not variant(b, s, callee["body"], v["source"]["span"])
                or product_name(b, i) is not None):
            return
        group.append((pos, i, j, s["name"] + "(…)"))
    if len(group) == len(c.args) and len({g[-1] for g in group}) == 1:
        return c.target(), group, []


def replacement(b, c, m):
    if (c.target() != "mem::replace" or c.block["callee"] != "std::mem::replace"
            or c.function not in c.names() or set(c.args) != {1, 2}):
        return
    a, j = c.args[1], c.args[2]
    r = b.definition(a)
    i = b.definition(j)
    if r is None or i is None:
        return
    w = b.events[i]
    s = w.get("aggregate")
    name = product_name(b, i)
    key = b.binding(m, m.endpoints[1])
    arg = c.argument(0)
    v = b.events[r]
    out = b.events[c.result]
    if (not name or not key or not arg or w["type"] != out["type"] or w["repr"] != out["repr"]
            or not c.written_position(1) or b.site(a) != c.site
            or b.v[key.local]["ty"] != w["type"] or not noncopy(b.events[a])
            or v.get("op") != "Ref" or v["type"] != b.events[a]["type"]
            or erased(v["type"]) != "&mut " + w["type"] or not path_to(b, r, i)
            or b.site(r) != c.block["arguments"][0] or list(arg[:2]) != b.site(r)["span"]):
        return
    if s["kind"] == "enum":
        if (s["arity"] or b.source(i) != s["adt"] + "::" + name
                or not variant(b, s, b.owner, (key.start, key.stop))):
            return
    elif s["kind"] != "struct" or not literal(b, i, s):
        return
    return c.function, [(2, i, j, name)], [r, a]


def credit(b, c, t, fn, group, support):
    ids, hits = [], []
    if any(len(seq) != len(group) for seq in t.words):
        return
    for index, (pos, i, j, name) in enumerate(group):
        e = b.events[j]
        if (supplied(b, c, i, j) != pos or e["repr"] != b.events[i]["repr"]
                or b.events[i]["fields"] or b.events[i]["unsize_slice"] or e["fields"]
                or b.site(j) != c.site or not on_site(b, i, t.m) or not on_site(b, j, t.m)):
            return
        suffix = "" if pos == 1 else f" as argument {pos}"
        text = quote(f"{fn} receives {name}{suffix}.")
        hit = receipt(b, t, i, text, text)
        if (not hit or not all(k == index and qualifier(b, j)(t.m, seq, k, width)
                               for seq, (k, width) in zip(t.words, hit[1:], strict=True))):
            return
        ids.extend((i, j))
        hits.append(hit)
    b.record(ids, hits, "constructed input at its exact parameter", via=support, unbound="fn")


def call_products(b):
    for z in b.kind["CallResult"]:
        c = call(b, z)
        if (not ordinary(b, c) or z != c.result or c.written[-1] != "call"
                or len(c.args) < 2 or c.site["lowering"]
                or not any((i := b.definition(j)) is not None and b.events[i].get("aggregate")
                           for j in c.args.values())):
            continue
        t = only(t for t in b.lines[c.written[8]] if endpoint(b, c, t.m))
        if not t or t.m.lane:
            continue
        proof = replacement(b, c, t.m) if c.target() == "mem::replace" else imported(b, c)
        if proof:
            fn, group, via = proof
            credit(b, c, t, fn, group, [*endpoint(b, c, t.m), *via])
