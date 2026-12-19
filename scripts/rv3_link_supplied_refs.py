"""References supplied to individual fields of an argument or iterable.

Resolve the written input and every compiler adjustment. A field can
stand on its own. Credit the entire argument only when all nonconstant
slots have distinct receipts on the same path.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_link_branch_products import condition
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import clause, lender
from rv3_observe import LEND, only, quote
from rv3_paths import written_row
from rv3_products import container, element
from rv3_receipts import inputs


def target(b, i, sent):
    c = call(b, sent)
    pos = b.events[sent]["ordinal"]
    span = b.site(i)["span"]
    if (not c or pos < 1 or c.args.get(pos) != sent or c.site["macros"] or b.events[c.result].get("callable")
            or pos > len(c.block["arguments"]) or c.block["arguments"][pos-1]["span"] != span):
        return
    if c.block.get("lang") == "IntoIterator":
        if (c.function == "into_iter" and pos == len(c.block["arguments"]) == 1 and c.site["span"] == span
                and "Desugaring(ForLoop)" in c.site["lowering"] and only(h for h in b.d.hir["cycle"]
                    if h[4] == b.owner and list(h[:2]) == c.site["callsite"] and h[0] < span[0] < span[1] < h[1])):
            yield "the iterable"
        return
    if (not c.written or c.written[2] != c.written[3] or c.block.get("call_source") != "Normal"
            or c.target() not in c.names()):
        return
    arg = c.argument(pos-1)
    if not arg or list(arg[:2]) != span:
        return
    if (b.events[i]["aggregate"].get("adt") == "Option" and c.block.get("method") and pos == 1
            and c.written[-1] == "method"):
        yield c.target()
    else:
        yield from container(b, c, pos, i)


def input_store(b, n, a, end):
    r = b.events[n]
    w = b.events[a]
    j = issued(b, a)
    if (j is None or reference(b, j) != a or b.site(j) != b.site(a) or w["fields"] or w["unsize_slice"]
            or not r["move_out"] or r["fields"] or r["copy_type"] != (b.events[j]["kind"] == "Shared")
            or not same_loan(b, b.events[j]) or not includes(b, j, end)):
        return
    q = b.events[j]
    p = q["place"]
    l = p["local"]
    first, src = a, j
    ty = b.v[w["place"]["local"]]["ty"]
    if b.scratch(l):
        first = only(b.defs[l])
        if (first is None or p["projection"] != ["deref"] or q["fields"]
                or not w["auto_ref"] or b.site(first) != b.site(a) or not path_to(b, first, j)
                or sole(b, first, LEND) != j or b.v[l]["ty"] != ty
                or not all(b.rows[h]["rule"] == "C8" for h in (a, j))):
            return
        src = issued(b, first)
        if (src is None or reference(b, src) != first or b.site(src) != b.site(a)
                or b.events[src]["kind"] != q["kind"] or b.events[src]["region"] == q["region"]
                or not includes(b, src, j) or not includes(b, src, end)
                or not same_loan(b, b.events[src])):
            return
        p = b.events[src]["place"]
        l = p["local"]
    if not b.root(l) or b.v[l]["guard_ref"] or b.events[src]["fields"]:
        return
    if not p["projection"]:
        pref = "&" if q["kind"] == "Shared" else "&mut "
        if (ty != pref + b.v[l]["ty"] or not only(h for h in b.d.hir["address"]
                if h[4] == b.owner and h[:2] == tuple(b.site(src)["span"]))):
            return
    elif (p["projection"] != ["deref"] or src != j or not w["auto_ref"]
          or q["loan"] is not None or ty != b.v[l]["ty"] or not b.v[l]["immutable_ref"]):
        return
    return src, first, j


def receipt(b, cue, src, j, goal, sent):
    shared = b.events[j]["kind"] == "Shared"
    kind = "an immutable reference" if shared else "a mutable reference"
    a, z = b.site(src)["span"]
    if not cue and any(owner == b.owner and leg[0] <= a < z <= leg[1] for (owner, _), leg in b.d.legs.items()):
        return
    for label, start in lender(b, src, False, cue, goal, kind):
        t = b.by_target[start[0]]
        if (not condition(b, sent, t.m, cue) or written_row(b, sent) != t.m.line
                or t.m.symbols[0].partition("@")[0] != t.m.column):
            continue
        refs = [start]
        if src != j:
            how = "immutably" if shared else "mutably"
            text = quote(f"{label} {how} for a reborrow into {goal}.")
            adjusted = clause(t, cue, "[Rr]ust borrows " + text, "[Bb]orrow " + text)
            if not adjusted:
                continue
            refs.append(adjusted)
        word = f"{kind} to {label}"
        offer = clause(t, cue, "[Tt]" + quote(f"his provides {word} for {goal}."),
                       "[Aa]" + quote(f"{word[1:]} supplies {goal}."))
        if offer:
            yield [*refs, offer]


def moved(b, i, n):
    w, r = b.events[i], b.events[n]
    l = w["place"]["local"]
    return (w["k"] == "Assignment" and r["k"] == "Move" and r["move_out"] and not r["fields"] and not r["place"]["projection"]
            and b.scratch(l) and w["place"] == r["place"] and not w["fields"]
            and w["type"] == r["type"] and erased(r["type"]) == b.v[l]["ty"]
            and b.v[l]["copy_type"] == r["copy_type"] and not w["unsize_slice"]
            and sole(b, i) == n and path_to(b, i, n))


def part(b, i, n, goal, sent, stack):
    a = b.definition(n)
    if (a is None or a in stack or b.site(n) != b.site(i) or not moved(b, a, n)
            or member(b, i, n) != tuple(b.site(a)["span"]) or b.site(a)["macros"]
            or b.site(a)["callsite"] != b.site(a)["span"]):
        return
    if b.events[a].get("aggregate"):
        return product(b, a, n, goal, sent, stack)
    if b.events[a].get("op") != "Ref" or not (data := input_store(b, n, a, sent)):
        return
    src, first, j = data
    l = b.events[src]["place"]["local"]
    cues = {t.words[0][0][0] for t in b.participants[l] if t.m.role == "dot" and t.words[0]
            and t.m.line == written_row(b, src)} - {"On this path, "}
    proof = only((q, hits) for q in cues for hits in receipt(b, q, src, j, goal, sent))
    if not proof:
        return
    cue, refs = proof
    indices = [first, n] if b.blocks[b.events[sent]["at"][0]].get("lang") == "IntoIterator" else [n]
    via = list(dict.fromkeys([i, sent, a, j, first, src]))
    if not b.reasons[n] and not b.rows[n]["rule"]:
        b.record(indices, refs, "reference supplied to one argument field",
                 via=[r for r in via if r not in indices])
    return cue, refs, [n, *via]


def product(b, i, n, goal, sent, stack):
    w = b.events[i]
    shape = w["aggregate"]
    if shape["kind"] not in ("array", "tuple", "struct", "enum") or "constants" not in shape:
        return
    slots = inputs(b, i)
    if (not slots or not moved(b, i, n) or len(set(shape["constants"])) != len(shape["constants"])
            or shape["kind"] == "enum" and (shape["adt"], shape["name"], shape["variant"]) != ("Option", "Some", 1)
            or shape["kind"] == "struct" and shape["variant"] != 0):
        return
    found = []
    for pos, j in slots.items():
        label = element(shape, pos, goal)
        if label and (data := part(b, i, j, label, sent, (*stack, i))):
            found.append(data)
    # A field receipt on the source does not establish a named
    # struct literal at a call. Keep the constructor evidence required
    # for that root, even if every field has an individual supply.
    if (n == sent and b.blocks[b.events[sent]["at"][0]].get("lang") != "IntoIterator"
            and shape["kind"] == "struct"
            and any(not f.isdecimal() for f in shape["fields"])):
        return
    if len(found) != len(slots) or len({q for q, _, _ in found}) != 1:
        return
    hits = [h for _, refs, _ in found for h in refs]
    if any(len({(h[0], h[s][0]) for h in hits}) != len(hits) for s in (1, 2)):
        return
    via = list(dict.fromkeys(j for _, _, ids in found for j in ids if j not in (i, n)))
    if not b.reasons[i] and not b.reasons[n] and not b.rows[i]["rule"] and not b.rows[n]["rule"]:
        b.record([i, n], hits, "all reference fields of an argument", via=via)
    return found[0][0], hits, [i, n, *via]


def supplied_refs(b):
    for i in b.kind["Assignment"]:
        w = b.events[i]
        if not w.get("aggregate") or not b.scratch(w["place"]["local"]):
            continue
        n = sole(b, i)
        if n is None or b.events[n].get("op") != "Call" or b.definition(n) != i:
            continue
        for goal in target(b, i, n):
            if product(b, i, n, goal, n, ()):
                break
