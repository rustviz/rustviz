"""A call glyph names an entire newly constructed input.

The receipt covers the construction and the transfer to the callee.
It says nothing about the provenance of individual fields. If several
arguments have the same constructor, prove their receipts together.
"""
from collections import defaultdict

from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_link_arguments import receipt, writer
from rv3_link_nested import endpoint, ordinary
from rv3_link_patterns import positional
from rv3_literals import literal
from rv3_observe import only, quote
from rv3_receipts import inputs


def product_name(b, i):
    e = b.events[i]
    s = e.get("aggregate")
    if (e["k"] != "Assignment" or not s or s["kind"] not in ("struct", "enum")
            or s["adt"] != e["type"].split("<")[0].split("::")[-1]
            or s["kind"] == "struct" and (s["name"] != s["adt"] or s["variant"] != 0)
            or len(set(s["constants"])) != len(s["constants"])):
        return
    tag = s["name"]
    if not s["arity"]:
        if (not s["fields"] and inputs(b, i) == {}
                and b.source(i).split("::")[-1] == tag):
            return tag
    elif positional(b, i):
        return tag + "(…)"
    elif s["kind"] == "struct" and literal(b, i):
        return tag + " { … }"


def supplied(b, c, i, j):
    e = b.events[j]
    pos = e["ordinal"]
    number = c.written_position(pos)
    if not number:
        return
    arg = c.argument(pos - 1)
    v = b.v[e["place"]["local"]]
    if (arg and e["op"] == "Call" and e["copy_type"] == v["copy_type"]
            and c.block["arguments"][pos - 1] == b.site(i) == v["source"]
            and writer(b, j, list(arg[:2])) == i):
        return number[0]


def claims(b, c, t, group):
    ids, hits = [], []
    label = product_name(b, group[0][0])
    if not label:
        return
    stem = f"{c.target()} receives {label}"
    # Do not let a missing operand silently turn a repeated constructor
    # into an apparently unique, unnumbered input.
    for seq in t.words:
        if sum(body == stem + "." or body.startswith(stem + " as argument ")
               for _, body in seq) != len(group):
            return
    for i, j in group:
        number = supplied(b, c, i, j)
        if (product_name(b, i) != label or not number
                or not on_site(b, i, t.m) or not on_site(b, j, t.m)):
            return
        suffix = "" if number == 1 else f" as argument {number}"
        words = quote(stem + suffix + ".")
        hit = receipt(b, t, i, words, words)
        if (not hit or hit in hits or not all(qualifier(b, j)(t.m, seq, k, width)
                for seq, (k, width) in zip(t.words, hit[1:], strict=True))):
            return
        ids.extend((i, j))
        hits.append(hit)
    return ids, hits


def constructed(b):
    for z in b.kind["CallResult"]:
        c = call(b, z)
        if not ordinary(b, c) or z != c.result:
            continue
        groups = defaultdict(list)
        for j in c.args.values():
            i = b.definition(j)
            s = i is not None and b.events[i].get("aggregate")
            if s and s["kind"] in ("enum", "struct"):
                groups[s["name"]].append((i, j))
        if not groups:
            continue
        t = only(t for t in b.lines[c.written[8]] if endpoint(b, c, t.m))
        if not t:
            continue
        for group in groups.values():
            if all(b.rows[n]["rule"] or b.reasons[n] for pair in group for n in pair):
                continue
            proof = claims(b, c, t, group)
            if proof:
                b.record(*proof, "freshly constructed call input", via=endpoint(b, c, t.m), unbound="fn")
