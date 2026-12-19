"""The written iterator input is moved before for enters its cycle.

Limit the evidence to the move at the resolved source token and the
private destination of that very instruction. The lowered IntoIterator
operand and the iteration receipts need their own wording.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import resolved_use
from rv3_link_conditional_moves import moves
from rv3_link_copies import private
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_observe import only
from rv3_transfers import noncopy, using


def lowered(b, i):
    e = b.events[i]
    if e.get("callee") != "std::iter::IntoIterator::into_iter" or e["arity"] != 1:
        return
    c = call(b, i)
    if (not c or c.result != i or c.block.get("lang") != "IntoIterator"
            or c.block["callee"] != e["callee"] or set(c.args) != {1}
            or c.site["macros"] or c.site["lowering"] != ["Desugaring(ForLoop)"]):
        return
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and list(h[:2]) == c.site["callsite"])
    if not loop:
        return
    j = c.args[1]
    a = b.definition(j)
    if a is None or sole(b, a) != j or (n := using(b, a)) is None:
        return
    s = b.site(n)
    x, y = s["span"]
    if (c.block["arguments"] != [s] or s["macros"] or s["lowering"] or not s["span"] == s["callsite"] == c.site["span"]
            or b.site(a) != s or b.site(j) != c.site or not loop[0] < x < y < loop[1]
            or not path_to(b, n, j)):
        return
    read, w, arg = (b.events[k] for k in (n, a, j))
    l, k = read["place"]["local"], w["place"]["local"]
    v, storage = b.v[l], b.v[k]
    if (v["needs_drop"] or not noncopy(read) or not noncopy(arg) or w["place"]["projection"] or w["place"] != arg["place"]
            or read["place"]["projection"] or arg["op"] != "Call" or arg["fields"] or arg["ordinal"] != 1
            or v["immutable_ref"] or storage["immutable_ref"] or v["ref"] != storage["ref"]
            or storage["copy_type"] or not b.scratch(k) or not private(b, a, k, s["span"])
            or storage["source"]["lowering"] or not resolved_use(b, l, s["span"], True)
            or not read["repr"] == arg["repr"] == w["repr"]
            or not read["repr"]["glue"] == v["needs_drop"] == storage["needs_drop"]
            or w["type"] != arg["type"] or not erased(read["type"]) == erased(w["type"]) == v["ty"] == storage["ty"]):
        return
    # Require the returned iterator itself to be moved intact into
    # the slot for this exact loop. Only region labels may differ.
    u = sole(b, i)
    if u is None or not noncopy(b.events[u]) or b.events[u]["type"] != e["type"]:
        return
    saved = only(b.peers(b.events[u]["at"], "Assignment"))
    if saved is None or using(b, saved) != u:
        return
    save = b.events[saved]
    loc = save["place"]["local"]
    ty = erased(e["type"])
    if (save["place"]["projection"] or save["fields"] or save["unsize_slice"] or save["successor"] is not None
            or not b.site(saved) == b.site(u) == c.site or b.v[loc]["source"]["callsite"] != c.site["callsite"]
            or only(b.defs[loc]) != saved or not b.v[loc]["ty"] == erased(save["type"]) == ty):
        return
    if v["ref"]:
        if not v["ty"].startswith("&mut "):
            return
        inner = v["ty"][5:]
        if inner.startswith("std::vec::Vec<") and inner.endswith(">"):
            inner = inner[len("std::vec::Vec<"):-1]
        elif inner.startswith("[") and inner.endswith("]"):
            inner = inner[1:-1]
        else:
            inner = None
        if inner is not None:
            if ty != "std::slice::IterMut<'_, " + inner + ">":
                return
        elif ty != v["ty"]:
            return
    elif ty != v["ty"]:
        return
    return n, a, j, u, saved


def loop_inputs(b):
    for i in b.kind["CallResult"]:
        data = lowered(b, i)
        if not data:
            continue
        n, a, j, u, saved = data
        loss = only(moves(b, a))
        if not loss or b.reasons[n] or b.rows[n]["rule"]:
            continue
        _, t, label, cue, hit = loss
        l = b.events[n]["place"]["local"]
        if (cue or not anchored(b, t.m) or t.m.symbols[0].partition("@")[0] != label
                or any(v.m.role == "arrow" and v.m.line == t.m.line for v in b.overlays[0, l])):
            continue
        b.record([n, a], [hit], "move at the written iterator input", via=[j, i, u, saved])
