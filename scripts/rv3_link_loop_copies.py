"""Read the source copy on a shared reference used as a loop operand."""
import re

from rv3_borrows import erased
from rv3_contact import access_name, anchors, on_site, qualifier, resolved_use
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import loop_result, outcomes


def copied_reference(b, c, i, stage, n):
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
    # Local type spelling elides the bound on a dyn trait object.
    ty = re.sub(r"\((dyn [\w:]+) \+ '_\)", r"\1", erased(r["type"]))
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
