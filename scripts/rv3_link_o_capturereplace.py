"""Replace the value *behind* the mutable reference held by FnMut.

The fresh pointer in drop elaboration must lead back to the actual
capture slot. Only the normal continuation installs the new aggregate.
"""
from rv3_contact import resolved_use
from rv3_link_captured import construction, environment
from rv3_link_o_captureremnants import creator, exact, normal
from rv3_link_o_projections import binding
from rv3_observe import only
from rv3_paths import outcomes
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def pointee(b, f, i, n):
    e, run = b.events[i], b.events[n]
    p = f.place
    if (not f.by_ref or f.immutable or f.through or p != dict(local=1, projection=["deref", dict(field=0), "deref"])
            or not binding(f.parent, f.binding, f.binding.local) or e["place"] != p or not e["replace"]
            or e["tracked"] or e["drop_live"] or e["glue_paths"] != [p]
            or e["absent"] or e["initialized"] or e["arrivals"]
            or run["type"] != f.ty or run["fields"] or run["guard"] or not run["pointer"]
            or run["place"]["projection"] != ["deref"] or run["place"]["local"] < len(b.v)):
        return False
    # normal has already replayed this pointer in the retained graph.
    # Require the one copy of the FnMut field at this exact terminator.
    step = only(run["pointer"]["path"])
    return (step and step["op"] == "Copy" and step["at"] == e["at"]
            and step["input"] == dict(local=1, projection=p["projection"][:-1])
            and step["dest"] == dict(local=run["place"]["local"], projection=[])
            and run["runtime"][1] == step["at"][1] + 1)


def replacement(b, i, f):
    e = b.events[i]
    a = e["normal"]
    w = only(b.peers(a, "Assignment", f.place))
    j = only(b.peers(a, "ReferentWrite", f.place))
    site = b.site(i)
    op = written(b, i)
    if (w is None or j is None or only(b.defs[1]) != w or b.events[w]["type"] != f.ty
            or b.events[w]["fields"] != [None] or b.events[w]["successor"] or b.events[j]["successor"]
            or b.site(w) != site or b.site(j) != site or not op or op[-1] != "assign"
            or op[6:8] != tuple(site["span"]) or op[2] != op[3] or op[2] != site["line"]
            or b.pred.get(tuple(a)) != {tuple(e["at"])}
            or not resolved_use(f.parent, f.binding.local, site["span"], True)):
        return
    m = using(b, w)
    if m is None or not noncopy(b.events[m]) or b.events[m]["type"] != f.ty or b.site(m) != site:
        return
    d = b.definition(m)
    if d is None:
        return
    rhs = b.events[d]
    agg = rhs.get("aggregate")
    if (not agg or agg["kind"] != "struct" or not agg["destructor"] or agg["adt"] != f.ty
            or rhs["type"] != f.ty or not inputs(b, d) or rhs["place"] != b.events[m]["place"]
            or rhs["place"]["projection"] or rhs["at"][0] != e["at"][0] or rhs["at"][1] >= e["at"][1]
            or b.site(d)["span"] != list(op[10:12]) or b.site(d)["macros"] or outcomes(b, rhs["at"][0])):
        return
    return [d, m, w, j]


def readings(b, i, n, f, via):
    name = f.binding.name
    cue = "Inside the closure, "
    explain = [(cue, f"Rust drops the old value in the captured {name} before replacing it."),
               ("", f"The FnMut closure writes to {name} through its captured mutable reference.")]
    brief = [(cue, f"old value in the captured {name} dropped."),
             ("", f"{name} written through the FnMut closure’s mutable capture.")]
    # The two sentences describe one direct closure, with the qualifier
    # on its first sentence. Do not carry that context into a nested body.
    start, stop = b.site(i)["span"]
    enclosing = only(h for h in b.d.hir["closure"] if h[0] <= start < stop <= h[1])
    if (not enclosing or f.parent.raw["kind"] != "Fn" or f.parent.body != b.owner
            or list(enclosing[:2]) != b.v[1]["source"]["span"]):
        return
    for t in f.parent.participants[f.binding.local]:
        if (exact(b, f, t, [i, n, *via[1:]], name) and tuple(b.site(i)["span"]) in b.d.tokens[t.m.handle]
                and (f.binding.start, f.binding.stop) in b.d.tokens[t.m.handle]
                and t.words == [explain, brief]):
            # Cite the explicitly qualified destruction. The adjacent write
            # corroborates the destination but is a separate operation.
            yield t.target, [0, 1], [0, 1]


def run(b):
    if (b.raw["kind"] != "Closure" or not b.v[1]["ref"] or b.v[1]["immutable_ref"]
            or not b.kind["ReferentWrite"] or not b.kind["DropSite"]):
        return
    built = construction(b)
    if not built or len(built[2]) != 1 or not creator(b, built) or not (f := only(environment(b))):
        return
    for i in b.kind["DropSite"]:
        n = normal(b, i)
        if n is None or not pointee(b, f, i, n) or not (via := replacement(b, i, f)):
            continue
        if hit := only(readings(b, i, n, f, via)):
            b.record([i, n], [hit], "old referent dropped through the FnMut capture", capture=f.binding, via=via)
