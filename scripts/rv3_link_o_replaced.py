"""What happens to the old value on the way to a particular write.

A static replacement is tied to the same projected place on the unique
normal continuation. An untracked field behind a mutable reference
needs a retained drop *and* a referent write. An erased drop instead
needs an independent proof that the place has nothing left to drop.
Neither case credits the assignment itself.
"""
from rv3_borrows import erased
from rv3_contact import access_name, column, field_at, on_site, qualifier
from rv3_destruction import verify_retained
from rv3_inventory import unoccupied
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_overwrites import same_place
from rv3_paths import written_row
from rv3_receipts import article
from rv3_transfers import type_label
from rv3_writes import field_in_test, written


def writer(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    if (not e["replace"] or not e["glue"] or not b.root(l) or b.rows[i]["lane"] != "normal"
            or e["drop_origins"] or not e["normal"] or b.blocks[e["at"][0]]["targets"][:1] != [e["normal"]]):
        return
    a = same_place(b, i)
    if a is None:
        return
    edit = written(b, a)
    site = b.site(i)
    w = b.events[a]
    if (not edit or edit[-1] != "assign" or site != b.site(a) or site["macros"]
            or site["span"] != site["callsite"] or list(edit[6:8]) != site["span"]
            or not w["repr"]["glue"] or w["successor"] is not None
            or only(j for j in b.defs[l] if b.events[j]["place"] == p
                    and written_row(b, j) == written_row(b, i)) != a):
        return
    return a


def absent(b, i):
    """No destruction for this exact site, including every incoming path."""
    e = b.events[i]
    p = e["place"]
    if (not e["tracked"] or not e["drop_live"] or not e["glue_paths"]
            or any(x["at"] == e["at"] and not x["cleanup"]
                   for x in b.raw["runtime"] + b.raw["runtime_graph"])):
        return False
    if not p["projection"]:
        return bool(unoccupied(b.raw, e, b.events, b.defs))
    if p not in e["absent"] or e["initialized"] or e["glue_paths"] != [p]:
        return False
    # A field moved before the drop can be reinitialized. Require the
    # exact absent root on every immediate predecessor in rustc's replay.
    block = e["at"][0]
    preds = {k for k, _ in b.pred[block, 0]}
    cuts = [r for r in e["arrivals"] if len(r["via"]) == 2]
    return (bool(cuts) and len(cuts) == len(preds) and {tuple(r["via"]) for r in cuts} == {(k, block) for k in preds}
            and all(r["absent"] and not (r["any"] or r["root"] or r["whole"]) for r in cuts))


def retained(b, i, a):
    """One unconditional drop of the old value through this &mut field."""
    e, w = b.events[i], b.events[a]
    p = e["place"]
    l = p["local"]
    if (p["projection"][:1] != ["deref"] or not w["fields"] or not b.v[l]["ref"]
            or b.v[l]["immutable_ref"] or not b.v[l]["ty"].startswith("&mut ")
            or e["glue_paths"] != [p] or e["tracked"] or e["drop_live"]):
        return
    r = only(b.peers(w["at"], "ReferentWrite", p))
    n = only(b.peers(e["at"], "RuntimeDrop"))
    if (r is None or b.events[r]["successor"] != w["successor"]
            or n is None or b.rows[n]["rule"] or b.reasons[n]):
        return
    run = b.events[n]
    graph = {x["bb"]: x for x in b.raw["runtime_graph"]}
    normal = [x for x in graph.values() if x["at"] == e["at"] and not x["cleanup"]]
    if (run["place"] != p or run["pointer"] or run["saved"] or run["guard"] or run["variant_gate"]
            or run["fields"] != w["fields"] or erased(run["type"]) != erased(w["type"])
            or [x["bb"] for x in normal] != [run["runtime"][0]] or verify_retained(b, e, run, graph) != p):
        return
    return n, r


def subject(b, a, m):
    """MIR field order and spellings plus the exact left side in HIR."""
    w = b.events[a]
    p = w["place"]
    l = p["local"]
    label = column(b, l, m, field=True)
    name = access_name(b, a, m)
    if not name or not label or name.lstrip("*") != label:
        return
    key = m.binding
    x, y = b.site(a)["span"]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= y
               and h[5:7] == (key.start, key.stop) and h[-1] == key.name)
    if not use or b.d.by_definition.get((b.body, key.start, key.stop)) != key:
        return
    path = p["projection"]
    span = use[:2]
    if path[:1] == ["deref"]:
        ty = b.v[l]["ty"]
        if not ty.startswith(("&mut ", "std::boxed::Box<")):
            return
        path = path[1:]
        if not path:
            if (w["fields"] or ty != "std::boxed::Box<" + erased(w["type"]) + ">"
                    or not x < use[0] < use[1] == y):
                return
            return name
    elif not path and erased(w["type"]) != b.v[l]["ty"]:
        return
    if len(path) != len(w["fields"]):
        return
    indices = ()
    members = b.d.members[key]
    for step, part in zip(path, w["fields"], strict=True):
        if not isinstance(step, dict) or "field" not in step or not part:
            return
        indices += (step["field"],)
        field = only(h for h in b.d.hir["field"] if h[4] == b.owner and x <= h[0] < h[1] <= y
                     and h[6:8] == span and str(h[-1]) == part)
        if (not field or indices in members and field_at(members, indices) != part
                or part.isdecimal() and str(step["field"]) != part):
            return
        span = field[:2]
    if span == (x, y):
        return name


def erased_receipt(b, i, a, t, name):
    w = b.events[a]
    p = w["place"]
    no = quote("This write runs no destructor for " + name + ".")
    short = quote("No destructor for " + name + ".")
    ctx = qualifier(b, i)
    # A condition can head a two-sentence statement. Check its typed
    # first half as well as the specific no-destructor clause.
    if p["projection"][:1] == ["deref"]:
        full = "[Tt]his assignment writes a new value to " + quote(name + ".")
        brief = quote(name + " is written here.")
    elif ty := type_label(erased(w["type"])):
        if ty == "tuple" and not p["projection"] and b.v[p["local"]].get("product_fields"):
            count = str(b.v[p["local"]]["product_fields"])
            full = quote(name + " now holds a tuple with " + count + " fields.")
            brief = quote(name + " holds a tuple (" + count + " fields).")
        else:
            full = quote(name + " now holds " + article(ty) + ".")
            brief = quote(name + " holds " + article(ty) + ".")
    else:
        return
    hit = t.match([full, no], [brief, short], context=ctx)
    # An unqualified independent sentence is enough only if no other
    # condition shares the dot and no merged leg needs naming.
    if (p["projection"] and p["projection"][0] != "deref"
            and not any(prefix for seq in t.words for prefix, _ in seq)):
        hit = t.match(no, short, context=ctx)
    if hit:
        for seq, (start, width) in zip(t.words, hit[1:], strict=True):
            if seq.count(seq[start + width - 1]) != 1:
                return
        return hit


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or (a := writer(b, i)) is None:
            continue
        kept = retained(b, i, a)
        if not kept and not absent(b, i):
            continue
        p = b.events[i]["place"]
        for t in b.participants[p["local"]]:
            m = t.m
            if (m.role != "dot" or m.endpoints != (m.handle, None) or m.end != m.line
                    or not on_site(b, i, m) or not on_site(b, a, m) or not (name := subject(b, a, m))):
                continue
            if kept:
                if field_in_test(b, i, written(b, a)):
                    continue
                old = quote("Rust drops the old value in " + name + " before replacing it.")
                replace = quote("This assignment writes a new value to " + name + ".")
                hit = t.match([old, replace], ["[Oo]ld value in " + quote(name + " dropped."),
                                              quote(name + " is written here.")], context=qualifier(b, i))
            else:
                hit = erased_receipt(b, i, a, t, name)
            path = agreement(t, hit)
            if path in (None, "On this path, ") or kept and m.lane and not path:
                continue
            x, y = b.site(i)["span"]
            if not path and any(owner == b.owner and leg[0] <= x < y <= leg[1]
                                and part not in m.lane.split("/") for (owner, part), leg in b.d.legs.items()):
                continue
            if kept:
                n, ref = kept
                b.record([i, n], [hit], "destructor before a write through a mutable reference", via=[a, ref])
            else:
                b.record([i], [hit], "replacement runs no old destructor", via=[a])
            break
