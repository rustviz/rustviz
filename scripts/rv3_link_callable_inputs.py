"""Passing the callable receiver itself by reference.

The Fn traits give slot 1 to the receiver and slot 2 to the tuple of
written arguments. The caption names the reference taken by the call.
It cannot establish a move of the callable or supply an argument.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issue_store, mut_required
from rv3_calls import call
from rv3_link_address import reaches_call
from rv3_link_branch_products import record
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import paired, reference, subject
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_ref_inputs import inside
from rv3_link_updates import dot
from rv3_observe import LEND, only, quote
from rv3_paths import check_path
from rv3_receipts import inputs


def receiver(b, i, a):
    q, e = b.events[i], b.events[a]
    l = q["place"]["local"]
    v = b.v[l]
    site = b.site(i)
    if (q["k"] != "Borrow" or not b.root(l) or v["guard_ref"] or q["store"] != e["place"]
            or b.site(a) != site or not e["auto_ref"] or e["fields"] or e["successor"] is not None
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or issue_store(b, i) != a or not same_loan(b, q)):
        return False
    if reference(b, i) == a:
        return q["kind"] in ("Shared", "Mut { kind: Default }")
    # For a boxed dyn Fn the NLL type spells the object bound, while
    # the local table omits it. Reconstruct that one spelling exactly,
    # including the signature and its higher-ranked lifetimes.
    ty = v["ty"]
    prefix = "std::boxed::Box<"
    slot = e["place"]["local"]
    w = b.v[slot]
    return (q["kind"] == "Shared" and q["loan"] is not None and not q["place"]["projection"]
            and not q["fields"] and not e["place"]["projection"] and b.scratch(slot)
            and not b.raw["loans"][q["loan"]].get("activate") and inside(b, i, i)
            and w["ref"] and w["immutable_ref"] and w["copy_type"] and w["ty"] == "&" + ty
            and ty.startswith(prefix + "dyn ") and ty.endswith(">") and "std::ops::Fn(" in ty
            and erased(e["type"]) == "&" + prefix + "(" + ty[len(prefix):-1] + " + '_)>")


def packet(b, c):
    n = c.args[2]
    j = b.definition(n)
    if j is None or sole(b, j) != n or b.site(j) != c.site or b.site(n) != c.site:
        return
    e, r = b.events[j], b.events[n]
    shape = e.get("aggregate")
    v = b.v[r["place"]["local"]]
    if (not shape or shape["kind"] != "tuple" or shape["arity"] != c.written[-2]
            or inputs(b, j) is None or e["place"] != r["place"] or e["type"] != r["type"]
            or not r["move_out"] or r["k"] != "Move" or r["fields"] or r["copy_type"] != v["copy_type"]
            or erased(r["type"]) != v["ty"] or not v["ty"].startswith("(")):
        return
    if shape["arity"] == 0:
        if v["ty"] != "()":
            return
    elif shape["arity"] == 1:
        arg = c.argument(0)
        if (not arg or not c.written[7] < arg[0] < arg[1] < c.written[1]
                or not v["ty"].endswith(",)")):
            return
    else:
        return
    return j, n


def dispatch(b, i, a, j, c):
    e = b.events[a]
    shared = b.events[i]["kind"] == "Shared"
    r = b.events[j]
    if (r["k"] != "Move" or r["op"] != "Call" or r["ordinal"] != 1 or not r["move_out"]
            or r["copy_type"] != shared or r["fields"] or r["place"] != e["place"]
            or r["type"] != e["type"] or not inside(b, i, j)):
        return
    family, method = ("Fn", "call") if shared else ("FnMut", "call_mut")
    if (not c.written or c.written[-1] != "call" or not c.block["method"]
            or c.site != b.site(j) or c.site["macros"] or c.site["lowering"]
            or c.site["span"] != c.site["callsite"] or c.block["call_source"] != "Normal"
            or c.block["callee"] != "std::ops::" + family + "::" + method
            or b.events[c.result].get("callable") != family
            or list(c.written[6:8]) != b.site(i)["span"]
            or c.block["arguments"] != [b.site(i), c.site] or not reaches_call(b, i, c)):
        return
    pack = packet(b, c)
    if pack:
        return family, pack


def separate_glyph(b, i, t, anchor, name, c):
    """A parameter may have a separate call glyph above its scope dot."""
    result = b.events[c.result]
    end = only(n for n in b.kind["LoanEnd"] if b.events[n]["at"] == result["at"]
               and b.events[n]["successor"] == result["successor"] and edge_matches(b, i, n))
    if (end is None or not b.v[t.m.binding.local]["arg"] or b.events[i]["kind"] == "Shared"
            or not all(len(seq) == 1 for seq in t.words) or subject(b, i, anchor.m) != name):
        return False
    hit = paired(b, i, anchor, quote(f"The mutable borrow of {name} ends when {name} returns."),
                 quote(f"The mutable borrow of {name} ends on return from {name}."))
    return agreement(anchor, hit) == "" and all(seq[0][0] == "" for seq in t.words)


def caption(b, i, a, j, t, c, family):
    m = t.m
    q = b.events[i]
    l = q["place"]["local"]
    name = subject(b, i, m, roles=("call",))
    if not name or not anchored(b, m):
        return
    # A coincident loan dot and call glyph can display a combined
    # hover. Cite the call itself and require both targets to agree
    # about the receiver, its placement and the visible caption.
    anchor = only(s for s in b.participants[l] if s.m.role == "dot" and s.m.handle == m.handle
                  and s.m.binding == m.binding and s.m.symbols == m.symbols and s.m.column == m.column
                  and s.m.line == m.line and s.m.lane == m.lane)
    if (not anchor or not all(dot(b, n, anchor.m) for n in (i, a, j))
            or anchor.m.words != m.words and not separate_glyph(b, i, t, anchor, name, c)):
        return
    mutable = family == "FnMut"
    kind, article = ("mutable", "a") if mutable else ("immutable", "an")
    target = family + " call"
    who = name
    detail = need = ""
    if not q["fields"]:
        if (c.target() != b.root(l) or q["place"]["projection"] not in ([], ["deref"])
                or tuple(b.site(i)["span"]) not in b.d.tokens[m.handle]):
            return
    else:
        if (len(q["fields"]) != 1 or len(q["place"]["projection"]) != 1
                or c.target() != "(" + name + ")" or not name.startswith(b.root(l) + ".")
                or not b.v[q["store"]["local"]]["ty"].startswith(("&mut " if mutable else "&") + "{closure@")):
            return
        start, stop = c.written[6:8]
        if (stop - 1 - len(q["fields"][0].encode()), stop - 1) not in b.d.tokens[m.handle]:
            return
        target = "call"
        who = "the closure in " + name
        if mutable:
            if not mut_required(b, m, q["place"]):
                return
            label = "requires mut on " + b.root(l)
            detail, need = " (" + label + ")", ", " + label
    ex = "[Tt]" + quote(f"he {target} takes {article} {kind} reference to {who}{detail}.")
    br = quote(f"{name} borrowed for the {target} ({kind}{need}).")
    hit = paired(b, i, t, ex, br)
    cue = agreement(t, hit)
    if cue not in (None, "On this path, ") and check_path(b, j, m, cue):
        return hit


def callable_inputs(b):
    for result in b.kind["CallResult"]:
        if b.events[result].get("callable") not in ("Fn", "FnMut"):
            continue
        c = call(b, result)
        if not c or set(c.args) != {1, 2}:
            continue
        j = c.args[1]
        a = b.definition(j)
        if a is None or sole(b, a, {"Move"}) != j:
            continue
        i = only(b.peers(b.events[a]["at"], LEND))
        if i is None or not receiver(b, i, a):
            continue
        proof = dispatch(b, i, a, j, c)
        if not proof:
            continue
        family, pack = proof
        l = b.events[i]["place"]["local"]
        hit = only(h for t in b.participants[l] if (h := caption(b, i, a, j, t, c, family)))
        if hit:
            record(b, [a, j], [hit], "reference taken by the " + family + " call", [i, result, *pack])
