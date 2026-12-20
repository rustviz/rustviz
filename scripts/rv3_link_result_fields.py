"""A binding receives a single field of a successful call result."""
from rv3_borrows import erased
from rv3_calls import logo
from rv3_contact import on_site, qualifier
from rv3_link_arguments import receipt
from rv3_link_payloads import agreement, dots, receiving, returned, returned_arrow, source_pattern
from rv3_literals import location, pattern_row
from rv3_observe import READS, only, quote
from rv3_products import field_of
from rv3_transfers import noncopy, using


def slot(b, c, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    step = only(p["projection"])
    if (not isinstance(step, dict) or e["k"] not in READS or e["op"] != "Use"
            or e["ordinal"] != 0 or b.site(n)["macros"]
            or b.events[c.result]["place"]["local"] != l
            or not (noncopy(e) or e["k"] == "Copy" and e["copy_type"] and not e["move_out"])):
        return
    if "constant_index" in step:
        index = step["constant_index"]
        i, size = index["offset"], index["min_length"]
        if (not index["from_end"] and not e["fields"] and 0 <= i < size
                and v["ty"] == f'[{erased(e["type"])}; {size}]'):
            return i, f"element {i} of "
        return
    i = step.get("field")
    field = only(e["fields"])
    size = v.get("product_fields")
    if not field or i is None or not size or not 0 <= i < size:
        return
    if field.isdecimal():
        if field != str(i):
            return
    else:
        # Confirm a named position against a complete construction of
        # the very result place in the body rustc identifies as callee.
        callee = only(raw for raw in b.d.bodies.values() if raw["name"] == c.block["callee"])
        if not callee:
            return
        fields = only({tuple(r["aggregate"]["fields"]) for r in callee["events"]
                       if r.get("aggregate") and r["aggregate"]["kind"] == "struct"
                       and r["place"] == dict(local=0, projection=[]) and erased(r["type"]) == v["ty"]
                       and r["aggregate"]["arity"] == size})
        if not fields or len(set(fields)) != len(fields) or len(fields) != size or fields[i] != field:
            return
    return i, field_of("", field)


def binding(b, c, i, n):
    write, read = b.events[i], b.events[n]
    p = write["place"]
    l = p["local"]
    v = b.v[l]
    site = b.site(i)
    # A transfer of a reference can instantiate a new NLL region in
    # the recipient. Both types must agree with its erased local type.
    if (p["projection"] or not b.root(l) or write["fields"]
            or erased(read["type"]) != v["ty"] or erased(write["type"]) != v["ty"]
            or read["copy_type"] != v["copy_type"] or site != b.site(n)
            or site["macros"] or site["span"] != site["callsite"]):
        return
    dst = receiving(b, i, n)
    if dst and source_pattern(b, dst[1], c.written[:2]) and site["span"] == v["source"]["span"]:
        return dst[0]
    # A field expression such as f().0, instead of a pattern (x, _) = f().
    pat = v.get("pattern")
    name = only(v.get("names", ()))
    if (not pat or not name or name["place"] != p or not v["user"] or pat["macros"]
            or v["source"]["span"] != name["source"]["span"]):
        return
    expr = only(r for r in b.d.hir["field"] if r[4] == b.owner and list(r[:2]) == site["span"]
                and r[6:10] == c.written[:4] and [str(r[10])] == read["fields"])
    init = only(r for r in b.d.hir["initializer"] if r[4] == b.owner
                and list(r[:2]) == site["span"] and list(r[10:12]) == pat["span"])
    if expr and init and init[10] <= v["source"]["span"][0] < v["source"]["span"][1] <= init[11]:
        return only(r for r in b.d.hir["binding"] if list(r[:2]) == v["source"]["span"]
                    and r[4] == name["name"])


def reaches(b, c, n, pos):
    def sibling(j):
        other = slot(b, c, j)
        return other and other[0] != pos

    return b.reaches(c.result, n) or b._reaches(c.result, n, sibling=sibling)


def loss(b, n, c, arrow, part, path):
    h = arrow.endpoints[0]
    key = b.d.temp_bindings.get(h)
    if (not key or (key.start, key.stop, key.line) != c.written[:3]
            or arrow.symbols[0].partition("@")[0] != b.d.columns.get(h)):
        return
    label = "[" + part[0].upper() + part[0] + "]" + quote(part[1:] + " moved out.")
    words = [label, quote("You can’t use the whole temporary.")]
    for t in b.participants[key.local]:
        m = t.m
        if (not location(b, t, key.local) or m.handle != h or m.endpoints != (h, None)
                or m.line != arrow.line or m.lane != arrow.lane or not pattern_row(b, n, m)):
            continue
        hit = t.match(words, words, context=qualifier(b, n))
        if agreement(t, hit) == path:
            return hit


def direct(b, c, arrow):
    if arrow.symbols[0] != c.target() or not on_site(b, c.result, arrow):
        return False
    for t in b.lines[arrow.line]:
        m = t.m
        if (m.endpoints != arrow.endpoints or m.symbols != arrow.symbols or m.lane != arrow.lane
                or m.end != m.line or not logo(c, m)):
            continue
        tokens = b.d.tokens.get(m.handle, ())
        if only(r for r in b.d.hir["application"] if r[4] == b.owner and r[8] == m.line
                and r[6:8] in tokens) == c.written:
            return True
    return False


def received(b, n, c, t, name, prefix):
    what = prefix + "the result of " + c.target()
    dot = receipt(b, t, n, quote(f"{name} receives {what}."), "[Ss]" + quote(f"tore {what} in {name}."))
    path = agreement(t, dot)
    if path is None:
        return
    # In a combined dot the first clause can carry a condition for
    # both sentences. Keep the condition in the actual citation.
    if not path and b.events[n]["type"] == "std::string::String" and noncopy(b.events[n]):
        joined = t.match([quote(f"{name} now owns a String."), quote(f"{name} receives {what}.")],
                         [quote(f"{name} owns a String."), quote(f"Store {what} in {name}.")],
                         context=qualifier(b, n))
        if agreement(t, joined):
            dot, path = joined, agreement(t, joined)
    part = prefix + c.target() + "’s result"
    copied = b.events[n]["k"] == "Copy"
    action, verb, effect = ("[Cc]opy", "copies", "a copy") if copied else ("[Mm]ove", "moves", "ownership")
    brief = action + quote(f" from {part} to {name}.")
    for a in b.overlays[1, t.m.binding.local]:
        m = a.m
        if not returned_arrow(b, n, a, t, name, c.target()):
            continue
        transfer = receipt(b, a, n, quote(f"{name} gets {effect} of {part}."), brief)
        if not transfer:
            transfer = receipt(b, a, n, "[Tt]" + quote(f"his {verb} {part} to {name}."), brief)
        if agreement(a, transfer) != path:
            continue
        if m.endpoints[0] is None:
            if direct(b, c, m):
                return [dot, transfer], True
        elif not copied and (lost := loss(b, n, c, m, part, path)):
            return [dot, transfer, lost], False


def result_fields(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or len(b.events[n]["place"]["projection"]) != 1:
            continue
        c = returned(b, n)
        if not c or b.events[c.result].get("callable"):
            continue
        part = slot(b, c, n)
        if not part or not reaches(b, c, n, part[0]) or not (key := binding(b, c, i, n)):
            continue
        for t, name in dots(b, i, key, c):
            proof = received(b, n, c, t, name, part[1])
            if not proof:
                continue
            hits, glyph = proof
            ids = [i, n]
            if glyph and not b.reasons[c.result]:
                ids.append(c.result)
            if any(not b.rows[j]["rule"] and not b.reasons[j] for j in ids):
                b.record(ids, hits, "field taken from a returned product",
                         via=[] if c.result in ids else [c.result],
                         rows={t.m.line: "end of let-else declaration"})
            break
