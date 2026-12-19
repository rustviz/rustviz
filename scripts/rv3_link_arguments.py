"""A product passed to a function whose result has a temporary column.

Tie the glyph to the actual written application *and* its result place.
Trace each input by MIR ordinal and its own HIR expression. This matters
for calls such as f((make(), make())) with two indistinguishable names.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call, logo
from rv3_contact import on_site, qualifier
from rv3_link_patterns import constructor, path_to
from rv3_literals import written
from rv3_observe import READS, only, quote
from rv3_products import container, element
from rv3_receipts import inputs
from rv3_results import result_names
from rv3_transfers import noncopy


def temporary(b, c, m):
    p = b.events[c.result]["place"]
    l = p["local"]
    if (not b.scratch(l) or p["projection"] or only(b.defs[l]) != c.result
            or not logo(c, m) or m.end != m.line or m.endpoints[0]
            or not on_site(b, c.result, m) or m.symbols[0] != c.target()):
        return False
    h = m.endpoints[1]
    key = b.d.temp_bindings.get(h)
    return (key is not None and key == b.binding(m, h) and (key.body, key.local) == (b.body, l)
            and m.symbols[1].partition("@")[0] == b.d.columns.get(h)
            and (key.start, key.stop, key.line) == c.written[:3]
            and list(c.written[:2]) == c.site["span"] == c.site["callsite"] == b.v[l]["source"]["span"])


def writer(b, j, span):
    read = b.events[j]
    i = b.definition(j)
    if (i is None or not noncopy(read) or read["place"]["projection"] or sole(b, i, READS) != j
            or b.site(i)["macros"] or not b.site(i)["span"] == b.site(i)["callsite"] == span
            or not path_to(b, i, j)):
        return
    e = b.events[i]
    if (e["place"] == read["place"] and read["type"] == e["type"]
            and b.v[e["place"]["local"]]["ty"] == erased(e["type"])):
        return i


def argument(b, i, j):
    c = call(b, j)
    pos = b.events[j]["ordinal"]
    if (not c or not c.written or not pos or c.args.get(pos) != j or c.site["macros"]
            or c.written[2] != c.written[3] or c.block.get("call_source") != "Normal"
            or c.target() not in c.names() or b.events[c.result].get("callable")):
        return
    arg = c.argument(pos - 1)
    if (arg and list(arg[:2]) == c.block["arguments"][pos - 1]["span"]
            and writer(b, j, list(arg[:2])) == i):
        return c


def receipt(b, t, i, explain, brief):
    """A unique occurrence on this glyph, under the same condition."""
    hit = t.match(explain, brief, context=qualifier(b, i))
    if not hit:
        return
    left, right = (seq[k][0] for seq, (k, _) in zip(t.words, hit[1:], strict=True))
    if left != right or left == "On this path, " and not t.m.lane:
        return
    for seq, (k, _) in zip(t.words, hit[1:], strict=True):
        if seq.count(seq[k]) != 1:
            return
    return hit


def compact(b, c, t, i, j):
    """A single fresh String in a positional variant, or the empty variant."""
    agg = b.events[i]["aggregate"]
    if agg["kind"] != "enum" or agg["adt"] != b.events[i]["type"].split("<")[0].split("::")[-1]:
        return
    tag = agg["name"]
    ids = [i, j]
    if not agg["arity"] and inputs(b, i) == {} and not agg["fields"]:
        pos = c.written_position(b.events[j]["ordinal"])
        if not pos:
            return
        suffix = "" if pos[1] == 1 else " as argument " + str(pos[0])
        text = f"{c.target()} receives {tag}{suffix}."
    else:
        q = constructor(b, i)
        if not q or agg["arity"] != 1 or set(q.operands) != {0}:
            return
        # This compact form has no ordinal. Another argument constructed
        # with the same variant could make the sentence ambiguous.
        for arg in c.args.values():
            if arg == j:
                continue
            origin = b.definition(arg)
            if origin is not None and (b.events[origin].get("aggregate") or {}).get("name") == tag:
                return
        read = q.operands[0]
        first = writer(b, read, q.members[0])
        maker = first is not None and call(b, first)
        if (not maker or maker.result != first or not maker.written or maker.target() != "String::from"
                or maker.block["callee"] != "std::convert::From::from"
                or b.events[first]["type"] != "std::string::String"):
            return
        ids.extend((first, read))
        text = f"The new String moves into {tag}(…), which is passed to {c.target()}."
    if all(on_site(b, n, t.m) for n in ids):
        hit = receipt(b, t, i, quote(text), quote(text))
        if hit:
            return ids, [hit]


def components(b, t, i, j, name, chain=()):
    if i in chain or not on_site(b, i, t.m) or not on_site(b, j, t.m):
        return
    if b.events[i]["k"] == "CallResult":
        c = call(b, i)
        if (not c or c.result != i or not c.written or c.target() not in c.names()
                or c.block.get("call_source") != "Normal" or b.events[i].get("callable")):
            return
        for fn in result_names(b, c):
            hit = receipt(b, t, i, "[Tt]he result of " + quote(fn + " moves into " + name + "."),
                          "[Mm]ove from " + quote(fn + "’s result into " + name + "."))
            if hit:
                return [i, j], [hit]
        return
    q = written(b, i) or constructor(b, i)
    if not q or not q.operands:
        return
    ids = [i, j]
    hits = []
    for idx, read in q.operands.items():
        innermost = element(q.shape, idx, name)
        first = writer(b, read, q.members[idx])
        if not innermost or first is None:
            return
        proof = components(b, t, first, read, innermost, (*chain, i))
        if not proof or set(ids).intersection(proof[0]) or any(hit in hits for hit in proof[1]):
            return
        ids.extend(proof[0])
        hits.extend(proof[1])
    return ids, hits


def arguments(b):
    for i in b.kind["Assignment"]:
        if not b.events[i].get("aggregate"):
            continue
        j = sole(b, i, READS)
        if j is None or b.events[j].get("op") != "Call" or not (c := argument(b, i, j)):
            continue
        t = only(t for t in b.lines[c.written[8]] if temporary(b, c, t.m))
        if not t:
            continue
        proof = compact(b, c, t, i, j)
        if proof:
            reason = "variant passed to a function with an unnamed result"
        else:
            for name in container(b, c, b.events[j]["ordinal"], i):
                proof = components(b, t, i, j, name)
                if proof:
                    break
            reason = "returned components of an argument on a temporary result glyph"
        if proof and any(not b.rows[n]["rule"] and not b.reasons[n] for n in proof[0]):
            b.record(*proof, reason, via=[c.result])
