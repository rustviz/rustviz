"""The old field behind a named &mut on one selected branch.

For a let chain the replacement runs in the right operand of &&,
before the then block. In a plain if/else a repeated "On this path"
needs the displayed arm and its controlling switch, even if the row
has just one writer. Account for both the site and its retained drop.
"""
from rv3_departures import routes
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_branch_products import condition
from rv3_link_consumed import match_arm
from rv3_link_let_moves import chain, located
from rv3_link_o_projections import binding
from rv3_link_o_replaced import retained, subject, writer
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import outcomes
from rv3_writes import written


def selection(b, i, a, m, cue):
    """Find the exact switch and witness the chosen successor in HIR."""
    h = written(b, a)
    if (not cue or not m.lane or "/" in m.lane or not b.d.on_branch(m)
            or not all(condition(b, q, m, cue) for q in (i, a))):
        return
    leg = routes(b.d, b.raw).scopes.get(m.lane)
    if not leg:
        return
    cases = outcomes(b, b.events[i]["at"][0])
    if cases != outcomes(b, b.events[a]["at"][0]):
        return
    if cue == "When Rust matches Some, ":
        label = chain(b, i, h, cue)
        if (not label or not m.lane.endswith(".0") or leg[-1] != "if"
                or b.d.legs.get((b.owner, label)) != leg or not located(b, i, m, m.lane)):
            return
        test = only(q for q in b.d.hir["test"] if q[4] == b.owner and q[0] == leg[8]
                    and q[1] < h[0] < h[1] <= leg[9])
        if not test:
            return
        found = only(c for c in cases if c[:2] == ("variant", "Some")
                     and tuple(b.site(c[4])["span"]) == test[10:12])
        span = test[6:8]
    elif leg[-1] in ("if", "else"):
        if cue != "On this path, " or not dot(b, a, m):
            return
        span = leg[8:10]
        found = only(c for c in cases if c[:2] == ("bool", leg[-1] == "if")
                     and tuple(b.sites[loc(b.blocks[c[2]]["end"])]["span"]) == span)
    elif leg[-1] == "match":
        read = only(q for text, q in match_arm(b, i, local=True) if text == cue)
        if read is None or not dot(b, a, m):
            return
        span = tuple(b.site(read)["span"])
        found = only(c for c in cases if c[0] == "bool" and c[2] == b.events[read]["at"][0]
                     and b.d.source[slice(*leg[8:10])].decode() == str(c[1]).lower())
    else:
        return
    if not found:
        return
    checked = decision(b, *found[2:4])
    if not checked or checked[0] != found:
        return
    q, origin = checked[1]
    site = b.site(q)
    if not site["macros"] and site["span"] == site["callsite"] == list(span):
        return q, origin


def replacement(b, i, a, t, name):
    if not all(len(seq) >= 2 for seq in t.words):
        return
    cue = t.words[0][0][0]
    repeated = cue == "On this path, "
    second = cue if repeated else ""
    start = "this" if repeated else "This"
    full = [(cue, f"Rust drops the old value in {name} before replacing it."),
            (second, f"{start} assignment writes a new value to {name}.")]
    brief = [(cue, f"old value in {name} dropped."), (second, f"{name} is written here.")]
    if any(seq[:2] != pair or any(seq.count(u) != 1 for u in pair)
           for seq, pair in zip(t.words, (full, brief), strict=True)):
        return
    if steps := selection(b, i, a, t.m, cue):
        return (t.target, [0, 2], [0, 2]), steps


def run(b):
    for i in b.kind["DropSite"]:
        e = b.events[i]
        p = e["place"]
        l = p["local"]
        if (b.rows[i]["rule"] or b.reasons[i] or not e["replace"]
                or p["projection"][:1] != ["deref"] or len(p["projection"]) < 2
                or b.owner != b.body or not b.v[l]["user"] or b.v[l]["guard_ref"]
                or (a := writer(b, i)) is None or not (kept := retained(b, i, a))):
            continue
        n, ref = kept
        if (b.events[ref]["place"] != p or b.site(ref) != b.site(a)
                or not all(b.blocks[b.events[q]["at"][0]]["real"] for q in (i, a))):
            continue
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or not m.hit or m.endpoints != (m.handle, None)
                    or not binding(b, m.binding, l) or not anchored(b, m)
                    or not (name := subject(b, a, m)) or m.symbols[1]
                    or ".".join(k.partition("@")[0] for k in m.symbols[0].split(".")) != name):
                continue
            if got := replacement(b, i, a, t, name):
                cite, steps = got
                ids = [i, n]
                if all(not b.rows[q]["rule"] and not b.reasons[q] for q in (a, ref)):
                    ids += [a, ref]
                b.record(ids, [cite], "old field dropped before the selected write", via=[k for k in (*steps, a, ref) if k not in ids])
                break
