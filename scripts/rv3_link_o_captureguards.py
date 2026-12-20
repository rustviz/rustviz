"""A closure's shared receiver loan lasts through the guard destructor.

A lock passes the guard through Result::unwrap. A captured RefCell may
instead return it directly into a local binding. Locate its real normal
drop, and require the receiver region to stop at that very edge.
"""
import re

from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_boundaries import edges
from rv3_calls import call
from rv3_destruction import single_runtime
from rv3_link_call_ends import continuous
from rv3_link_captured import construction
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_link_o_captureremnants import creator, exact, straight
from rv3_link_o_innercaptures import single
from rv3_link_o_innerloans import inner_ref, slot, source
from rv3_observe import only
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy


def unwrap(b, c, ty):
    r = b.events[c.result]
    p = r["place"]
    l = p["local"]
    result = f"std::result::Result<{ty}, std::sync::PoisonError<{ty}>>"
    if (not b.scratch(l) or p["projection"] or not b.v[l]["needs_drop"]
            or b.v[l]["ty"] != result or erased(r["type"]) != result or only(b.defs[l]) != c.result):
        return
    m = sole(b, c.result, {"Move"})
    d = call(b, m) if m is not None else None
    if (not d or not noncopy(b.events[m]) or b.events[m]["type"] != r["type"]
            or b.events[m]["place"] != p or b.definition(m) != c.result
            or d.args != {1: m} or not d.argument(0) or d.argument(0)[:2] != c.written[:2]
            or d.written[-2:] != (1, "method") or d.target() != d.function or d.function != "unwrap"
            or d.block["callee"] != "std::result::Result::<T, E>::unwrap"
            or not d.block["method"] or d.block["call_source"] != "Normal"
            or d.block["arguments"] != [c.site] or d.block["end"][0] != r["successor"][0]
            or d.site["macros"] or d.site["span"] != d.site["callsite"]
            or d.block["targets"] != d.block["checked_targets"] or not d.block["checked"]):
        return
    return d.result, [m, d.result]


def guard(b, c, f):
    if c.block["call_source"] != "Normal" or c.target() != c.function:
        return
    specs = {
        "lock": ("std::sync::Mutex", "std::sync::MutexGuard"),
        "write": ("std::sync::RwLock", "std::sync::RwLockWriteGuard"),
        "borrow_mut": ("std::cell::RefCell", "std::cell::RefMut"),
    }
    if c.function not in specs:
        return
    base, kind = specs[c.function]
    if (c.block["callee"] != base + "::<T>::" + c.function
            or not f.ty.startswith(base + "<") or not f.ty.endswith(">")):
        return
    ty = kind + "<'_, " + f.ty[len(base) + 1:]
    if c.function == "borrow_mut":
        if not f.by_ref or not f.immutable:
            return
        return c.result, ty, []
    if not f.by_ref and noncopy(f.parent.events[f.operand]) and (found := unwrap(b, c, ty)):
        return found[0], ty, found[1]


def local(b, l, k):
    """A guard internal to the closure need not have its own column.
    Resolve its use to the binding token inside the exact let pattern.
    """
    v = b.v[l]
    debug = only(v.get("names", ()))
    if (not debug or debug["place"] != dict(local=l, projection=[])
            or debug["source"] != v.get("pattern") or debug["source"]["macros"]):
        return False
    x, z = debug["source"]["span"]
    h = b.d.hir
    use = only(r for r in h["use"] if r[4] == b.owner and list(r[:2]) == b.site(k)["span"])
    if not use or not x <= use[5] < use[6] <= z or use[-1] != debug["name"]:
        return False
    return (b.source(k) == use[-1]
            and only(r for r in h["definition"] if r[4] == b.owner and r[:2] == use[5:7]
                     and r[-1] == use[-1])
            and only(r for r in h["binding"] if r[:2] == use[5:7] and r[-2:] == (use[-1], "value")))


def access(b, w, d, ty):
    """The sole guard use before destruction is a mutable dereference.
    No move or second write may intervene on the normal history.
    """
    p = b.events[w]["place"]
    l = p["local"]
    k = only(j for j in b.users[l] if j != d and b.events[j]["k"] != "ScopeEnd")
    if k is None:
        return
    q = b.events[k]
    if (q["k"] != "Borrow" or q["place"] != p or q["kind"] != "Mut { kind: Default }"
            or q["loan"] is None or not b.reaches(w, k) or b.site(k)["macros"]
            or b.site(k)["span"] != b.site(k)["callsite"]):
        return
    if b.v[l]["user"]:
        if not local(b, l, k):
            return
    elif b.site(k) != b.site(w):
        return
    a = reference(b, k)
    m = sole(b, a, {"Move"}) if a is not None else None
    c = call(b, m) if m is not None else None
    payload = ty.split("<'_, ", 1)[1][:-1]
    if (not c or c.args != {1: m} or b.definition(m) != a or not noncopy(b.events[m])
            or c.block["arguments"] != [b.site(k)] or c.block["call_source"] != "OverloadedOperator"
            or c.block["callee"] != "std::ops::DerefMut::deref_mut"
            or b.events[m]["type"] != b.events[a]["type"] or erased(b.events[m]["type"]) != "&mut " + ty
            or erased(b.events[c.result]["type"]) != "&mut " + payload or not includes(b, k, c.result)
            or c.block["end"][0] != q["at"][0] or b.events[w]["successor"] != [q["at"][0], 0]):
        return
    via = only(s["via"] for s in b.events[d]["arrivals"] if s["via"] and s["via"][0] == q["at"][0])
    if via and len(via) >= 2 and b.events[c.result]["successor"] == [via[1], 0]:
        return [k, a, m, c.result]


def released(b, i, n, w, ty, h):
    q, e, r = b.events[i], b.events[n], b.events[w]
    p, l = r["place"], r["place"]["local"]
    d = only(b.peers(e["at"], "DropSite"))
    origins = [int(x) for x in re.findall(r"'\?(\d+)", r["type"])]
    if (d is None or p["projection"] or erased(r["type"]) != ty or b.v[l]["ty"] != ty
            or not b.v[l]["needs_drop"] or b.v[l]["copy_type"] or only(b.defs[l]) != w
            or r["successor"] not in b.blocks[r["at"][0]]["checked_targets"]
            or not continuous(b, i, n) or e["imaginary"]
            or e["issue"] != q["at"] or e["region"] != q["region"] or e["place"] != q["place"]):
        return
    z = b.events[d]
    bb = b.blocks[e["at"][0]]
    run = single_runtime(b, d)
    if (not bb["checked"] or bb["end"] != e["at"] or bb["targets"] != bb["checked_targets"]
            or edges(b, e["at"]) != [tuple(e["successor"])] or outcomes(b, e["at"][0])
            or z["place"] != p or not z["drop_live"] or z["glue_paths"] != [p]
            or z["initialized"] != [p] or z["absent"] or len(origins) != 1 or z["drop_origins"] != origins
            or z["normal"] != e["successor"] or not z["arrivals"] or not straight(b, z)
            or any(not (a["whole"] and a["any"] and a["root"]) or a["parts"] or a["absent"]
                   for a in z["arrivals"]) or run is None):
        return
    real = b.events[run]
    s = b.site(d)
    if (s["macros"] or s["span"] != s["callsite"] or s != b.site(run) or s != b.site(n)
            or real["type"] != ty or real["fields"] or real["pointer"] or real["saved"]):
        return
    if b.v[l]["user"]:
        pat = b.v[l].get("pattern")
        if (not pat or pat["macros"] or not only(t for t in b.d.hir["initializer"]
                if t[4] == b.owner and list(t[:2]) == b.site(w)["span"] and list(t[10:12]) == pat["span"])
                or s["span"] != [h[1] - 1, h[1]] or written_row(b, d) != h[3]):
            return
    elif not b.scratch(l) or b.source(d) != ";" or written_row(b, i) != written_row(b, d):
        return
    if used := access(b, w, d, ty):
        return [d, run], used


def observed(b, built, h, i):
    q = b.events[i]
    data = slot(b, built, i)
    if (not data or data[1] or q["kind"] != "Shared" or q["loan"] is not None
            or outcomes(b, q["at"][0]) or not (src := source(b, i, *data))):
        return
    f = data[0]
    w = inner_ref(b, i, f)
    if (w is None or not b.events[w]["auto_ref"] or reference(b, i) != w
            or not (c := single(b, i, w)) or not (value := guard(b, c, f))):
        return
    holder, ty, via = value
    n = only(j for j in b.kind["LoanEnd"] if edge_matches(b, i, j))
    if n is None or not (exit_pair := released(b, i, n, holder, ty, h)):
        return
    return f, src, c.function, [i, w, c.args[1], c.result, *via], [n, *exit_pair[0]], exit_pair[1]


def receipt(b, f, src, fn, origin, end):
    name, use, handle = src
    key = f.binding
    if use[:2] not in b.d.tokens[handle]:
        return
    actor = "the captured " + name
    stem = "the immutable borrow of " + actor + " ends"
    cue = "Inside the closure, "
    head = [f"{fn} borrows {actor} immutably.", f"immutable borrow of {actor} for {fn}."]
    tail = [stem + " here.", stem + "."]

    def hit(ids, phrases):
        words = [[(cue, text) for text in seq] for seq in zip(*phrases, strict=True)]
        return only((t.target, [0, len(phrases)], [0, len(phrases)]) for t in f.parent.participants[key.local]
                    if t.m.handle == handle and exact(b, f, t, ids, name) and t.words == words)

    if written_row(b, origin[0]) == written_row(b, end[0]):
        if t := hit(origin + end, [head, tail]):
            return [t]
    else:
        a = hit(origin, [head])
        z = hit(end, [tail])
        if a and z and a[0] != z[0]:
            return [a, z]


def run(b):
    if (b.raw["kind"] != "Closure" or not b.v[1]["immutable_ref"] or not b.kind["DropSite"]
            or not (built := construction(b)) or not (h := creator(b, built))):
        return
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (data := observed(b, built, h, i)):
            continue
        f, _, _, origin, end, used = data
        hits = receipt(b, *data[:-1])
        n = end[0]
        if not hits or b.reasons[n] or b.rows[n]["rule"] not in (None, "C10"):
            continue
        ids = [i] if b.rows[n]["rule"] else [i, n]
        b.record(ids, hits, "captured receiver is borrowed until the guard is dropped",
                 capture=f.binding, via=[j for j in origin + used + end if j not in ids])
