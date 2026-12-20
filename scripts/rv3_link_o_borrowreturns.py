"""A closure passed as an argument returns a reference through a capture.

Move and Copy both carry the reference itself. In that case the inner
issue reads one further Deref. With an explicit address of a captured
local the environment field already denotes the lender. A second Ref
of the temporary feeds the return slot and gets no credit here.
"""
from rv3_borrows import erased, issued, issue_store
from rv3_captures import forwarded, inside
from rv3_contact import column
from rv3_inventory import region_points
from rv3_link_branch_ends import unique
from rv3_link_captured import creation_lane, environment
from rv3_link_issuance import reference
from rv3_link_o_captureloans import field_use
from rv3_link_o_projections import binding
from rv3_link_o_redeclarations import noted
from rv3_observe import LEND, only, quote
from rv3_paths import outcomes, written_row


def result(b, i, k):
    q = b.events[i]
    w = issue_store(b, i)
    shared = q["kind"] == "Shared"
    if (w is None or issued(b, w) != i or b.site(w) != b.site(i)
            or only(b.peers(q["at"], LEND)) != i or q["store"]["projection"]
            or only(b.defs[q["store"]["local"]]) != w or not b.events[w]["auto_ref"]
            or b.events[w]["successor"] is not None or b.events[w]["fields"]):
        return
    if q["loan"] is None:
        if not shared or any(e["at"] == q["at"] for e in b.raw["loans"]):
            return
        table = b.raw["inferred"]
    else:
        if b.raw["loans"][q["loan"]].get("activate"):
            return
        table = b.raw["indexed"]
    start = q["at"][1]
    stop = b.blocks[k]["end"][1]
    points = region_points(table.get(str(q["region"]), ""))
    if start < stop and all((k, j) in points for j in range(start, stop + 1)):
        return w


def issue(b, f):
    key, a = f.binding, f.parent
    ctor, op = f.creation, f.operand
    sent = forwarded(a, ctor)
    if (not sent or not binding(a, key, key.local) or f.through or len(b.blocks) != 1
            or not b.blocks[0]["real"] or b.blocks[0]["cleanup"] or b.blocks[0]["targets"]
            or not b.blocks[0]["checked"] or b.blocks[0]["checked_targets"]
            or a.events[ctor]["op"] != "Aggregate" or a.events[ctor]["successor"] is not None
            or a.site(ctor) != a.site(op) or b.v[1]["source"] != a.site(ctor)
            or b.v[1]["closure"] != b.body or b.v[1]["ref"]):
        return
    c, arg = sent
    block = a.events[ctor]["at"][0]
    if (not a.blocks[block]["real"] or a.blocks[block]["cleanup"] or outcomes(a, block)
            or not c.block["checked"] or c.block["checked_targets"] != c.block["targets"]
            or not c.block["real"] or c.block["cleanup"] or a.events[arg]["k"] != "Move"
            or not a.events[arg]["move_out"] or c.block["callee"] != a.events[c.result]["callee"]
            or erased(a.events[arg]["type"]) != b.v[1]["ty"]):
        return
    debug = only(u for u in b.v[1].get("names", ()) if u["place"] == f.place)
    if (not debug or debug["name"] != key.name or debug["source"]["macros"]
            or debug["source"]["span"] != [key.start, key.stop]
            or debug["source"]["callsite"] != debug["source"]["span"]
            or f.place["projection"] != [{"field": a.events[op]["ordinal"]}] + (["deref"] if f.by_ref else [])):
        return
    place = dict(local=1, projection=[{"field": a.events[op]["ordinal"]}, "deref"])
    i = only(j for j in b.kind["Borrow"] if b.events[j]["place"] == place)
    if i is None or only(j for j in b.users[1] if b.events[j]["k"] in LEND) != i:
        return
    q = b.events[i]
    w = result(b, i, 0)
    shared = q["kind"] == "Shared"
    if (w is None or q["fields"] != [None] or shared != f.immutable
            or b.v[0]["immutable_ref"] != shared or not b.v[0]["ref"]):
        return
    if not f.by_ref:
        if (not a.v[key.local]["ref"] or f.ty != b.v[0]["ty"]
                or a.events[op]["k"] != ("Copy" if shared else "Move")
                or q["store"] != dict(local=0, projection=[])):
            return
        return i, [w]
    if (reference(b, i) != w or b.v[0]["ty"] != ("&" if shared else "&mut ") + f.ty
            or b.v[q["store"]["local"]]["ty"] != b.v[0]["ty"]):
        return
    j = only(n for n in b.kind["Borrow"] if b.events[n]["store"] == dict(local=0, projection=[]))
    if (j is None or b.events[j]["place"] != dict(local=q["store"]["local"], projection=["deref"])
            or b.events[j]["kind"] != q["kind"] or b.site(j) != b.site(i)
            or b.events[j]["at"] != [0, q["at"][1] + 1]):
        return
    r = result(b, j, 0)
    if r is not None:
        return i, [w, j, r]


def readings(b, f, i):
    site = b.site(i)
    a, key = f.parent, f.binding
    ctor = a.site(f.creation)
    x, y = site["span"]
    row = written_row(b, i)
    use = only(u for u in b.d.hir["use"] if x <= u[0] < u[1] <= y and u[4] == a.body)
    if (not use or use[2:4] != (row, row) or use[5:7] != (key.start, key.stop) or use[-1] != key.name
            or site["span"] != site["callsite"] or site["macros"] or site["lowering"]
            or ctor["span"] != ctor["callsite"] or ctor["line"] != row
            or only(h[:2] for h in b.d.hir["closure"] if h[0] < x < y <= h[1]) != tuple(ctor["span"])
            or y != ctor["span"][1] or use[1] != y):
        return
    actor = "the captured " + key.name
    if f.by_ref:
        if (not only(h for h in b.d.hir["address"] if h[:5] == (x, y, row, row, a.body))
                or b.d.source[x:use[0]] != (b"&" if f.immutable else b"&mut ")):
            return
    elif use[:2] == (x, y):
        actor = "the value behind " + actor
    else:
        return
    mode = "immutable" if f.immutable else "mutable"
    for t in a.participants[key.local]:
        m = t.m
        # The same column can have separate bindings on different
        # rows. Resolve this exact HIR use and its declaration on it.
        if (not m.hit or m.role != "dot" or m.binding != key or m.endpoints != (m.handle, None)
                or m.line != row or m.end != row or m.lane or b.d.stroke_lanes.get(m.id, "")
                or not creation_lane(f, m) or column(a, key.local, m) != key.name
                or b.d.chosen.get(m.handle) not in (None, key) or key not in b.d.declared[m.handle]
                or (key.start, key.stop) not in b.d.tokens[m.handle]
                or only(h for h, tokens in b.d.tokens.items() if use[:2] in tokens) != m.handle):
            continue
        part, shown = noted(a, t, key)
        if not part or not shown:
            continue
        lender = actor.removesuffix(key.name) + shown
        hit = part.match(quote(f"the {mode} borrow of {lender} starts here."),
                         quote(f"{lender} borrowed ({mode})."), context=inside)
        if hit and unique(t, hit):
            yield hit


def run(b):
    if (b.raw["kind"] != "Closure" or b.raw["source"]["macros"] or not b.v[0]["ref"]
            or not b.kind["Borrow"] or b.v[1]["ref"]):
        return
    for f in environment(b):
        data = issue(b, f)
        if not data:
            continue
        i, via = data
        # A single address use on this row already has an independent
        # capture proof. Only resolve a return that it cannot identify.
        if b.rows[i]["rule"] or b.reasons[i] or field_use(b, f, i):
            continue
        if hit := only(readings(b, f, i)):
            b.record([i], [hit], "captured lender of the closure return", capture=f.binding, via=via)
