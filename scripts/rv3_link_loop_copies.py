"""Read the source copy on a shared reference used as a loop operand."""
import re

from rv3_borrows import erased
from rv3_contact import access_name, anchors, on_site, qualifier, resolved_use
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import loop_result, outcomes


def copied_reference(b, c, i, stage, n, *, delivery=False):
    # arguments() has proved a single scratch definition reaching the
    # sole call argument. Keep the operation and local types separate.
    r, w, arg = (b.events[j] for j in (i, stage, n))
    p, tmp = r["place"], w["place"]
    l = p["local"]
    v, slot = b.v[l], b.v[tmp["local"]]
    s = b.site(i)
    if (p["projection"] or tmp["projection"] or not v["user"] or not v["immutable_ref"]
            or not slot["immutable_ref"] or not v["copy_type"] or not slot["copy_type"]
            or not r["copy_type"] or r["k"] != "Copy" or r["move_out"] or r["ordinal"]
            or r["fields"] or w["fields"] or arg["fields"] or w["auto_ref"] or w["unsize_slice"]
            or arg["k"] != "Move" or not arg["move_out"] or not arg["copy_type"]
            or arg["place"] != tmp or arg["ordinal"] != 1 or c.args != {1: n}
            or arg["type"] != w["type"] or erased(r["type"]) != erased(w["type"])
            or not (r["repr"] == arg["repr"] == w["repr"] == dict(glue=False, plain=False))):
        return
    ty = reference_type(r["type"])
    if (not ty.startswith("&") or ty.startswith("&mut ") or not v["ty"] == slot["ty"] == ty
            or s["macros"] or s["lowering"] or s["callsite"] != s["span"] or b.site(stage) != s
            or not resolved_use(b, l, s["span"], True) or c.block["arguments"] != [s]
            or c.block.get("lang") != "IntoIterator" or c.block["callee"] != "std::iter::IntoIterator::into_iter"
            or b.site(n) != c.site or c.site["macros"] or c.site["span"] != s["span"]
            or c.site["lowering"] != ["Desugaring(ForLoop)"]):
        return
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:2] == tuple(c.site["callsite"]))
    a, z = s["span"]
    if not loop or not loop[0] < a < z < loop[1]:
        return
    cases = outcomes(b, r["at"][0])
    needs = any(x[1] != "None" or loop_result(b, x) is None for x in cases)
    hits = []
    for t, name in anchors(b, l):
        m = t.m
        if (m.role != "dot" or m.endpoints != (m.handle, None) or m.line != m.end
                or not m.binding or (m.binding.body, m.binding.local) != (b.body, l)
                or m.lane != b.d.stroke_lanes.get(m.id, "") or m.symbols[0].partition("@")[0] != name
                or not on_site(b, i, m) or access_name(b, i, m) != name or b.source(i) != name
                or (a, z) not in b.d.tokens[m.handle]
                or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
                or not only(h for h in b.d.hir["definition"] if h[:2] == (m.binding.start, m.binding.stop)
                            and h[4] == b.owner and h[-1] == name)
                or not only(h for h in b.d.hir["use"] if h[:2] == (a, z) and h[-1] == name
                            and h[4:7] == (b.owner, m.binding.start, m.binding.stop))):
            continue
        if delivery:
            from rv3_link_updates import dot
            if (not m.hit or m.symbols[1] or not dot(b, i, m) or not on_site(b, n, m)
                    or b.d.chosen.get(m.handle) != m.binding
                    or not operand_token(b, i, m, cases)):
                continue
            article = "the" if needs else "The"
            full = f"{article} for loop copies the immutable reference in {name} and uses the copy to create its iterator."
            brief = f"{article} for loop gets a copy of the reference in {name}."
            if any(not seq or seq[0][1] != text or sum(w == text for _, w in seq) != 1
                   for seq, text in zip(t.words, (full, brief), strict=True)):
                continue
            hit = t.match(quote(full), quote(brief), context=qualifier(b, i, distinguish=needs))
        else:
            hit = t.match("[Tt]his copies the immutable reference in " + quote(name + "."),
                          "[Cc]opy from " + quote(name + "."), context=qualifier(b, i, distinguish=needs))
        cue = agreement(t, hit)
        if cue is None or cue == "On this path, ":
            continue
        if cue == "On each pass, " and not any(
                x[1] == "Some" and loop_result(b, x) is not None for x in cases):
            continue
        hits.append(hit)
    return only(hits)


def reference_type(ty):
    # Local type spelling elides the bound on a dyn trait object.
    return re.sub(r"\((dyn [\w:]+) \+ '_\)", r"\1", erased(ty))


def operand_token(b, i, m, cases):
    """A nested loop's pattern may lack a token on the definition.
    Require the outer Some edge producing that exact pattern binding,
    in addition to the resolved code-panel use required above.
    """
    key = m.binding
    token = key.start, key.stop
    if token in b.d.tokens[m.handle]:
        return True
    v = b.v[key.local]
    pat = v.get("pattern")
    if (not pat or pat["lowering"] != ["Desugaring(ForLoop)"] or pat["macros"]
            or tuple(pat["span"]) != token or b.d.equivalent[b.body, *token] != [key]):
        return False
    source = only(j for c in cases if c[1] == "Some" and (j := loop_result(b, c)) is not None)
    n = only(b.defs[key.local])
    if n is None or source is None or b.site(source)["callsite"] != pat["callsite"]:
        return False
    from rv3_transfers import using
    a = using(b, n)
    if a is None or b.events[a]["k"] != "Copy" or not b.reaches(n, i):
        return False
    place = b.events[a]["place"]
    return (place["local"] == b.events[source]["place"]["local"]
            and place["projection"] == [{"downcast": 1}, {"field": 0}]
            and b.events[a]["copy_type"] and not b.events[a]["move_out"])


def loop_delivery(b, c, i, stage, n):
    """Only a caption naming the loop as receiver supports both private steps.

    The explicit Copy is from the named reference. MIR moves the *copy*
    (never the source binding) directly from the scratch slot into the
    implicit call. Require a single loop and its actual iterator receiver.
    """
    from rv3_link_iterable_results import iterator_use
    from rv3_transfers import using
    read, w, arg = (b.events[x] for x in (i, stage, n))
    l = read["place"]["local"]
    tmp = w["place"]["local"]
    if (c.block.get("call_source") != "Normal" or not b.v[l]["ref"] or not b.v[tmp]["ref"]
            or not b.scratch(tmp) or b.v[l]["guard_ref"] or b.v[tmp]["source"] != b.site(i)
            or w["successor"] or using(b, stage) != i or b.definition(n) != stage
            or b.users[tmp] != [n] or len(arg["move_out"]) != 1
            or arg["at"] != [read["at"][0], read["at"][1] + 1]
            or any(j != i and b.events[j]["k"] == "Copy" and b.rows[j]["line"] == b.rows[i]["line"]
                   for j in b.users[l])):
        return
    # The compiler lowered a written loop operand, not an explicit
    # into_iter call on this line. Link it to the single HIR argument.
    s = b.site(i)
    expr = only(x for x in b.d.hir["argument"] if x[4] == b.owner
                and x[:2] == tuple(s["span"]) and x[6] == 0)
    if (not expr or not only(x for x in b.d.hir["application"] if x[4:6] == expr[4:6]
                             and list(x[:2]) == c.site["callsite"] and x[10:] == (1, "call"))
            or c.block["end"] != arg["at"]
            or c.block["checked_targets"] != c.block["targets"] or not c.block["real"]
            or c.block["cleanup"] or not c.block["checked"]):
        return
    hit = copied_reference(b, c, i, stage, n, delivery=True)
    if not hit or not (via := iterator_use(b, c, local_type=reference_type)):
        return
    into, moved, store, borrow, ref, res, receiver, operand, nxt = via
    result = b.events[into]
    slot = b.events[store]["place"]["local"]
    edge = result["successor"]
    if (not edge or edge[1] or b.events[store]["at"][0] != edge[0]
            or b.pred.get(tuple(edge)) != {tuple(result["at"])}
            or [p for p in c.block["targets"] if not b.blocks[p[0]]["cleanup"]] != [edge]
            or b.definition(moved) != into or b.site(moved) != c.site or b.site(store) != c.site
            or b.events[moved]["place"] != result["place"] or b.v[slot]["source"] != c.site
            or b.v[result["place"]["local"]]["ty"] != b.v[slot]["ty"]
            or b.events[borrow]["kind"] != "Mut { kind: Default }"
            or b.events[res]["kind"] != "Mut { kind: TwoPhaseBorrow }"
            or b.events[operand]["type"] != b.events[receiver]["type"]
            or b.events[borrow]["store"] != b.events[ref]["place"]
            or b.events[res]["store"] != b.events[receiver]["place"]
            or any(reference_type(b.events[k]["type"]) != "&mut " + b.v[slot]["ty"]
                   for k in (ref, receiver))
            or b.events[nxt].get("callee") != "std::iter::Iterator::next"
            or any(not b.blocks[b.events[k]["at"][0]]["checked"] for k in via)):
        return
    b.record([i, stage, n], [hit], "copy of a shared reference delivered to the for loop", via=via)
    return True
