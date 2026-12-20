"""Follow two distinct Deref calls before one slice method.

"Deref’s result" is the vector reference. The next Deref takes its
reborrow. The final clause describes the slice receiver, without
identifying the second Deref return. Leave that result open.
"""

from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_deref import Coercion, consumer, includes
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_patterns import path_to
from rv3_link_phases import input_call
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row


DEREF = "std::ops::Deref::deref"


def receiver(b, n, callee):
    """An unambiguous successful call taking one new shared reference."""
    r = b.events[n]
    c = call(b, n)
    if (not c or r["k"] != "CallResult" or c.result != n or not c.written or c.written[-1] != "method"
            or set(c.args) != {1} or not c.block.get("method") or r["callee"] != callee
            or r["callable"] or r["fields"] or r["place"]["projection"]
            or c.site["macros"] or c.site["callsite"] != c.site["span"]):
        return
    block, dest = c.block, r["successor"]
    if (block["cleanup"] or not block["real"] or not block["checked"] or block.get("invalid")
            or block["checked_targets"] != block["targets"] or dest[1]
            or only(t for t in block["targets"] if not b.blocks[t[0]]["cleanup"]) != dest
            or b.pred.get(tuple(dest)) != {tuple(r["at"])}
            or b.v[r["place"]["local"]]["ty"] != erased(r["type"])
            or not r["place"]["local"] or only(b.defs[r["place"]["local"]]) != n):
        return
    m = c.args[1]
    a = b.definition(m)
    u = b.events[m]
    if (a is None or sole(b, a) != m or u["k"] != "Move" or not u["move_out"] or not u["copy_type"]
            or u["fields"] or u["place"] != b.events[a]["place"] or u["type"] != b.events[a]["type"]
            or b.site(m) != c.site):
        return
    j = issued(b, a)
    w, arg = b.events[a], block["arguments"][0]
    if (j is None or reference(b, j) != a or not includes(b, j, n)
            or w["fields"] or w["unsize_slice"] or b.site(j) != b.site(a)
            or b.site(j)["macros"] or b.site(j)["span"] != b.site(j)["callsite"]
            or written_row(b, j) != written_row(b, n)):
        return
    q = b.events[j]
    if q["fields"] or q["kind"] != "Shared" or not same_loan(b, q):
        return
    if callee == DEREF:
        formal = c.argument(0)
        if (block["call_source"] != "OverloadedOperator" or w["auto_ref"]
                or not formal or list(formal[:2]) != arg["span"] or arg["macros"]
                or arg["callsite"] != arg["span"] or arg["span"] != b.site(j)["span"]
                or not b.scratch(r["place"]["local"]) or [q["at"][0], q["at"][1]+1] != r["at"]):
            return
    elif not w["auto_ref"] or not input_call(b, a, m) or not path_to(b, j, n):
        return
    return Coercion(j, a, (), m, n, erased(r["type"]).removeprefix("&"), False)


def chain(b, n, vec):
    x = receiver(b, n, DEREF)
    if not x:
        return
    guard = b.events[x.first]
    src = guard["place"]["local"]
    v = b.v[src]
    guard_ty = f"std::cell::Ref<'_, {vec}>"
    g = only(b.defs[src])
    if (guard["loan"] is None or guard["place"]["projection"] or v["ty"] != guard_ty
            or not v["needs_drop"] or v["copy_type"] or v["ref"] or g is None
            or b.events[g]["k"] != "CallResult" or not path_to(b, g, x.first)
            or erased(b.events[x.store]["type"]) != "&" + guard_ty):
        return
    init = receiver(b, g, "std::cell::RefCell::<T>::borrow")
    if not init:
        return
    cell = b.events[init.first]
    root = cell["place"]["local"]
    cell_ty = f"&std::cell::RefCell<{vec}>"
    if (cell["place"]["projection"] != ["deref"] or cell["loan"] is not None
            or b.v[root]["ty"] != cell_ty or not b.v[root]["immutable_ref"]
            or erased(b.events[init.store]["type"]) != cell_ty or not b.root(root)
            or not resolved_use(b, root, b.site(init.first)["span"], True)):
        return
    j = sole(b, n, {"Borrow"})
    a = reference(b, j) if j is not None else None
    m = sole(b, a, {"Move"}) if a is not None else None
    next_call = call(b, m) if m is not None else None
    y = receiver(b, next_call.result, DEREF) if next_call else None
    if (not y or y.first != j or b.events[j]["loan"] is not None
            or b.events[j]["at"] != b.events[n]["successor"] or b.site(n) != b.site(y.result)
            or b.site(x.first) != b.site(j) or b.events[j]["place"] != dict(b.events[n]["place"], projection=["deref"])
            or erased(b.events[a]["type"]) != "&" + vec
            or erased(b.events[y.result]["type"]) != "&[" + vec[len("std::vec::Vec<"):-1] + "]"):
        return
    for pos in (n, y.result):
        ref = b.v[b.events[pos]["place"]["local"]]
        if not ref["copy_type"] or not ref["immutable_ref"] or not ref["ref"]:
            return
    end = consumer(b, y)
    if not end:
        return
    c, ordinal, steps = end
    item = vec[len("std::vec::Vec<"):-1]
    result = {"first": f"std::option::Option<&{item}>", "iter": f"std::slice::Iter<'_, {item}>"}
    if (ordinal != 1 or c.target() != c.function or erased(b.events[c.result]["type"]) != result.get(c.function)
            or c.site != b.site(n) or not includes(b, x.first, c.result)
            or b.events[steps[0]]["at"] != b.events[y.result]["successor"]
            or not all(b.rows[i]["rule"] == "C8" for i in steps)
            or not receiver(b, c.result, "core::slice::<impl [T]>::" + c.function)):
        return
    return init, x, y, c, steps


def captions(b, t, name, method, named, repeated, via):
    prefix = "On each pass, " if repeated else ""
    ex, br = [], []

    def add(cue, full, short):
        ex.append((cue, full))
        br.append((cue, short))

    if named:
        add(prefix, f"Rust borrows {name} immutably to dereference it.",
            ("i" if repeated else "I") + f"mmutable borrow of {name} for dereferencing.")
        add(prefix, ("t" if repeated else "T") + f"he next deref call reborrows deref’s result for {name} immutably.",
            ("i" if repeated else "I") + f"mmutable reborrow of deref’s result for {name} for the next deref call.")
        src = name
    else:
        if len(t.words[0]) == 4:
            cue = "In the Some arm, "
            local = t.m.binding.local
            k = only(i for i in b.kind["CallerBoundary"] if b.events[i]["place"] == dict(local=local, projection=[])
                     and on_site(b, i, t.m) and check_path(b, i, t.m, cue))
            if k is None or not b.v[local]["arg"]:
                return
            e = b.events[k]
            if e["imaginary"] or edges(b, e["at"]) != [tuple(e["successor"])] or not outcomes(b, e["at"][0]):
                return
            via.append(k)
            add(cue, f"no further direct use of the reference parameter {name} is needed.",
                f"no further direct use of {name}.")
        add("", f"borrow reborrows *{name} immutably.", f"Immutable reborrow of *{name} for borrow.")
        add("", "deref reborrows deref’s result immutably.", "Immutable reborrow of deref’s result for deref.")
        src = name + ".borrow()"
    add("", f"{method} reborrows the slice from {src} immutably.",
        f"Immutable reborrow of the slice from {src} for {method}.")
    if t.words == [ex, br]:
        return t.target, [0, len(ex)], [0, len(br)]


def tandem_derefs(b):
    for n in b.kind["CallResult"]:
        e = b.events[n]
        if e["callee"] != DEREF or not erased(e["type"]).startswith("&std::vec::Vec<"):
            continue
        vec = erased(e["type"])[1:]
        if not vec.endswith(">"):
            continue
        proof = chain(b, n, vec)
        if not proof:
            continue
        init, x, y, c, steps = proof
        slot = b.events[init.result]["place"]["local"]
        named = bool(b.root(slot))
        anchor = x.first if named else init.first
        local = b.events[anchor]["place"]["local"]
        name = b.root(local)
        recv = name if named else name + ".borrow()"
        line = written_row(b, n)
        if (not named and (sole(b, init.result, {"Borrow"}) != x.first
                           or b.events[init.result]["successor"] != b.events[x.first]["at"]
                           or b.site(init.result)["span"] != b.site(x.first)["span"])):
            continue
        if (b.d.source[slice(*c.site["span"])].decode() != f"{recv}.{c.function}()"
                or only(i for i in b.kind["Borrow"] if b.events[i]["place"] == b.events[anchor]["place"]
                        and written_row(b, i) == line) != anchor):
            continue
        row = [t for t in b.participants[local] if t.m.line == line and not t.m.lane]
        dot, glyph = (only(t for t in row if t.m.role == role) for role in ("dot", "call"))
        if not dot or not glyph or dot.m.handle != glyph.m.handle or dot.m.binding != glyph.m.binding:
            continue
        key = dot.m.binding
        if (not key or (key.local, key.body, key.name) != (local, b.body, name)
                or not {(key.start, key.stop), tuple(b.site(anchor)["span"])} <= b.d.tokens.get(dot.m.handle, set())):
            continue
        if named:
            if not only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                        and h[:2] == tuple(b.site(init.result)["span"]) and h[10:12] == (key.start, key.stop)):
                continue
        elif not only(h for h in b.d.hir["parameter"] if h[4:] == (b.owner, local-1)
                      and h[:2] == (key.start, key.stop)):
            continue
        repeated = check_path(b, n, dot.m, "On each pass, ")
        if repeated and not named:
            continue
        path = "On each pass, " if repeated else ""
        ids = [x.result, y.store, y.moved]
        if named:
            ids.extend([x.store, x.moved])
        via = [*init.steps(), *x.steps(), *y.steps(), *steps, c.result]
        refs = []
        for t in (dot, glyph):
            m = t.m
            if (not m.hit or m.lane or m.symbols != (name, "") or m.end != line
                    or subject(b, anchor, m, roles=("dot", "call")) != (name if named else "*" + name)
                    or not all(on_site(b, i, m) and check_path(b, i, m, path)
                               for i in (*x.steps(), *y.steps(), c.result))):
                break
            hit = captions(b, t, name, c.function, named, repeated, via)
            if not hit:
                break
            refs.append(hit)
        else:
            record(b, ids, refs, "vector reborrowed from the first Deref result for the next Deref", via)
