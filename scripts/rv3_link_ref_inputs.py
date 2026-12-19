"""Direct adjustments of a named reference for a call.

Distinguish passing r, a written &*r followed by a second Ref, and
borrowing through &mut T as shared. Prove the written argument, each
intermediate store and the particular move to the callee.
"""
from rv3_arguments import sole
from rv3_contact import on_site
from rv3_inventory import region_points
from rv3_link_address import formal, reaches_call
from rv3_link_issuance import paired, reference, subject
from rv3_link_phases import input_call
from rv3_observe import only, quote
from rv3_results import parameter


def inside(b, i, j):
    q = b.events[i]
    table = b.raw["inferred" if q["loan"] is None else "indexed"]
    return tuple(b.events[j]["at"]) in region_points(table.get(str(q["region"]), ""))


def adjustment(b, i):
    q = b.events[i]
    l = q["place"]["local"]
    if (q["place"]["projection"] != ["deref"] or not b.root(l) or not b.v[l]["ref"]
            or q["kind"] not in ("Shared", "Mut { kind: Default }") or b.site(i)["macros"]):
        return
    a = reference(b, i)
    shared = q["kind"] == "Shared"
    if a is None:
        return
    auto = b.events[a]["auto_ref"]
    seq = [i, a]
    j = sole(b, a)
    x, z = b.site(i)["span"]
    if not auto:
        pieces = ["&*" + b.root(l)] if shared else ["&mut", "*" + b.root(l)]
        if (b.v[l]["immutable_ref"] or b.source(i, "span").split() != pieces
                or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, z))):
            return
    elif not shared:
        return
    elif j is not None and b.events[j]["k"] == "Borrow":
        child = b.events[j]
        if (child["loan"] is not None or child["region"] == q["region"]
                or child["place"] != dict(q["store"], projection=["deref"])
                or b.site(j) != b.site(i) or not inside(b, i, j)
                or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, z))
                or b.source(i, "span").split() != ["&*" + b.root(l)]):
            return
        a = reference(b, j)
        if (a is None or not b.events[a]["auto_ref"]
                or b.v[child["store"]["local"]]["ty"] != b.v[q["store"]["local"]]["ty"]):
            return
        seq.extend((j, a))
        j = sole(b, a)
    elif b.source(i, "span") != b.root(l):
        return
    if j is None:
        return
    move = b.events[j]
    if (move["k"] != "Move" or move["copy_type"] != shared or not move["move_out"]
            or not inside(b, seq[-2], j) or move["place"] != b.events[a]["place"]):
        return
    c = input_call(b, a, j)
    if (not c or not reaches_call(b, i, c) or c.written[-1] not in ("method", "call")
            or c.written[-1] == "method" and not c.block.get("method")):
        return
    return c, move["ordinal"], [*seq, j]


def phrases(b, c, slot, seq, label):
    i = seq[0]
    param = formal(b, c, slot)
    if not param and not b.events[seq[1]]["auto_ref"]:
        # Explicit &*m and &mut *m can be passed to a type parameter.
        # The MIR call fixes its actual substitution. Only look up
        # the label in the bound function body, at this ordinal.
        param = parameter(c, slot)
    method = c.written[-1] == "method"
    receiver = slot == 1 and method
    one = receiver or len(c.block["arguments"]) == 1 + int(method)
    functions = list(c.names())
    if (not method and c.block["callee"].endswith("::" + c.target())
            and c.block["callee"] not in functions):
        functions.append(c.block["callee"])
    for fn in functions:
        numbered = None if one or method else f"argument {slot} of {fn}"
        if len(seq) == 5:
            dest = param + " in " + fn if param else fn if one else numbered
            if not dest:
                continue
            yield ("[Rr]ust takes an immutable reference to " +
                   quote(label + " and passes an immutable reborrow to " + dest + "."),
                   quote(label + " borrowed (immutable), then reborrowed for " + dest + " (immutable)."))
        elif b.events[i]["kind"] != "Shared":
            if param:
                dest = param + " in " + fn
                yield (quote(dest + " receives a mutable borrow of " + label + "."),
                       "[Mm]utable borrow of " + quote(label + " for " + dest + "."))
        elif b.v[b.events[i]["place"]["local"]]["immutable_ref"]:
            if one:
                yield (quote(fn + " reborrows " + label + " immutably."),
                       "[Ii]mmutable reborrow of " + quote(label + " for " + fn + "."))
            elif numbered:
                yield ("[Aa]" + quote(numbered[1:] + " receives an immutable reborrow of " + label + "."),
                       "[Ii]mmutable reborrow of " + quote(label + " for " + numbered + "."))
        elif receiver:
            yield (quote(fn + " borrows " + label + " immutably."),
                   "[Ii]mmutable borrow of " + quote(label + " for " + fn + "."))
        elif param:
            dest = param + " in " + fn
            yield (quote(dest + " receives an immutable borrow of " + label + "."),
                   "[Ii]mmutable borrow of " + quote(label + " for " + dest + "."))


def ref_inputs(b):
    # Two colocated calls can both match an old unqualified caption.
    # Clear those conflicts before looking for a distinct branch cue.
    from rv3_placement import separate
    separate(b)
    for i in b.kind["Borrow"]:
        if b.reasons[i] or b.rows[i]["rule"] or not (chain := adjustment(b, i)):
            continue
        c, slot, seq = chain
        for t in b.participants[b.events[i]["place"]["local"]]:
            pos = c.argument(slot - 1)
            if (not (label := subject(b, i, t.m)) or not pos or pos[2:4] != (t.m.line, t.m.line)
                    or c.written[2] == c.written[3] and not on_site(b, c.result, t.m)):
                continue
            for full, brief in phrases(b, c, slot, seq, label):
                hit = paired(b, i, t, full, brief)
                # paired checks both prefixes and requires a real lane
                # for "On this path". Reject repeated clauses as well.
                if hit and all(words.count(words[k]) == 1
                               for words, (k, _) in zip(t.words, hit[1:], strict=True)):
                    reason = "shared adjustment of a reference for this call"
                    if len(seq) == 5:
                        reason = "written address and reborrow through a reference"
                    elif b.events[i]["kind"] != "Shared":
                        reason = "explicit mutable borrow of a referent for this call"
                    b.record(seq, [hit], reason, via=[c.result])
                    break
            if b.reasons[i]:
                break
