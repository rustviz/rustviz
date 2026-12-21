"""A final use and a shared Ref feeding one named call operand.

The call may have no normal successor. Check its operand at the
terminator itself, including the local function's declared parameter
and type. A loop argument must pass this very operand through break.
"""
from rv3_borrows import erased, issued
from rv3_boundaries import edges
from rv3_calls import Call, call
from rv3_contact import resolved_use
from rv3_inventory import region_points
from rv3_link_issuance import reference
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import combined
from rv3_link_o_tempends import checked
from rv3_link_o_testinputs import parameter
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes


def operand(b, i):
    q = b.events[i]
    p = q["place"]
    src = p["local"]
    dest = q["store"]["local"]
    depth = len(p["projection"])
    if (q["kind"] != "Shared" or q["loan"] is not None or q["fields"] or depth not in (1, 2)
            or p["projection"] != ["deref"] * depth or q["store"]["projection"]
            or not b.root(src) or not b.scratch(dest) or any(u["at"] == q["at"] for u in b.raw["loans"])):
        return
    k, offset = q["at"]
    typed = only(r for r in b.raw["projected_refs"] if r["at"] == q["at"])
    path = [[0, "shared"]] + ([[1, "other"]] if depth == 2 else [])
    if (not typed or typed["deref"] != path or any(typed[u] != q[u] for u in ("region", "store", "place"))
            or not checked(b, k) or outcomes(b, k) or b.source(i) != b.root(src)
            or not resolved_use(b, src, b.site(i)["span"], True)):
        return
    for l in (src, dest):
        v = b.v[l]
        if not v["ref"] or not v["immutable_ref"] or not v["copy_type"] or v["guard_ref"]:
            return
    ty = b.v[dest]["ty"]
    if (not ty.startswith("&") or ty.startswith("&mut ")
            or b.v[src]["ty"] != (ty if depth == 1 else "&std::boxed::Box<" + ty[1:] + ">")):
        return
    a = reference(b, i)
    last = only(b.peers(q["at"], "ReferenceLastUse", dict(local=src, projection=[])))
    read = only(b.users[dest])
    if (a is None or b.defs[dest] != [a] or issued(b, a) != i or not b.events[a]["auto_ref"]
            or b.events[a]["unsize_slice"] or last is None or b.events[last]["also_defines"]
            or b.site(a) != b.site(i) or b.site(last) != b.site(i) or read is None):
        return
    arg = b.events[read]
    points = set(region_points(b.raw["inferred"].get(str(q["region"]), "")))
    if (arg["k"] != "Move" or arg["op"] != "Call" or not arg["move_out"] or not arg["copy_type"]
            or arg["place"] != q["store"] or arg["fields"] or arg["type"] != b.events[a]["type"]
            or erased(arg["type"]) != ty or arg["at"] != [k, offset+1] or arg["at"] != b.blocks[k]["end"]
            or not b.reaches(a, read) or b.definition(read) != a
            or tuple(q["at"]) not in points or tuple(arg["at"]) not in points
            or any(b.site(j)["span"] != b.site(j)["callsite"] or b.site(j)["macros"]
                   or b.site(j)["lowering"] or b.rows[j]["lane"] != "normal" for j in (i, a, last, read))):
        return
    return a, last, read


def written(b, i, part):
    span = tuple(b.site(i)["span"])
    if part[:2] == span:
        return part[2] == part[3] == b.site(i)["line"]
    # One unconditional break is the complete value of this loop.
    cycle = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[:4] == part[:4])
    if not cycle or part[:4] not in b.d.hir["loop"]:
        return False
    exit_ = only(h for h in b.d.hir["exits"] if h[4:] == part[:4])
    if (not exit_ or exit_[:4] not in b.d.hir["break"]
            or not only(h for h in b.d.hir["jump"] if h[4] == b.owner and h[:4] == exit_[:4]
                        and h[6:] == (cycle[5], "break"))
            or not part[0] < exit_[0] < span[0] < span[1] == exit_[1] < part[1]):
        return False
    src = b.d.source
    return (src[part[0]:span[0]].split() == [b"loop", b"{", b"break"]
            and src[span[1]:part[1]].split() == [b";", b"}"])


def receiver(b, i, read):
    e = b.events[read]
    slot = e["ordinal"]
    block = b.blocks[e["at"][0]]
    site = b.site(read)
    app = only(b.applications.get(tuple(site["span"]), ()))
    args = block.get("arguments")
    if (not args or not 1 <= slot <= len(args) or not app or app[4] != b.owner
            or app[-2:] != (len(args), "call") or block.get("method") or block.get("call_source") != "Normal"
            or not block.get("callee") or app[6] != app[0] or app[7] >= app[1]):
        return
    raw = only(r for r in b.d.bodies.values() if r["name"] == block["callee"])
    if not raw:
        return
    sent = list(b.peers(e["at"], READS))
    by_slot = {b.events[r]["ordinal"]: r for r in sent}
    if (len(sent) != len(by_slot) or set(by_slot) != set(range(1, len(args)+1))
            or any(b.events[r]["op"] != "Call" or b.site(r) != site for r in sent)):
        return
    if raw["vars"][0]["ty"] == "!":
        if (edges(b, e["at"]) or not block["targets"] or any(not b.blocks[k]["cleanup"] for k, _ in block["targets"])
                or any(True for _ in b.peers(e["at"], "CallResult"))):
            return
        c = Call(b, None, site, block, by_slot, app, block["callee"])
    else:
        c = call(b, read)
        if (not c or c.written != app or c.site != site or c.args != by_slot
                or c.written_position(slot) != (slot, len(args)) or b.events[c.result]["callable"]
                or erased(b.events[c.result]["type"]) != raw["vars"][0]["ty"]):
            return
    if (c.target() != block["callee"] or c.function != c.target()
            or not only(h for h in b.d.hir["application"] if h == app)):
        return
    for k, s in enumerate(args):
        part = c.argument(k)
        if (not part or list(part[:2]) != s["span"] or s["span"] != s["callsite"] or s["macros"] or s["lowering"]
                or not app[7] < part[0] < part[1] < app[1] or k+1 == slot and not written(b, i, part)):
            return
    if dest := parameter(b, c, slot):
        return dest, [*sent, *([] if c.result is None else [c.result])]


def receipts(b, i, dest):
    p = b.events[i]["place"]
    l = p["local"]
    name = b.root(l)
    action = "reborrow of *" if len(p["projection"]) == 1 else "borrow of **"
    a = "an immutable " + action + name
    full = dest + " receives " + a + "."
    brief = "Immutable " + action + name + " for " + dest + "."
    prev = "This is the last direct use of the " + ("caller’s " if b.v[l]["arg"] else "") + "reference in " + name + "."
    short = "Last direct use of " + ("parameter " if b.v[l]["arg"] else "") + name + "."
    for t in b.participants[l]:
        m = t.m
        if (m.lane or m.column != name or not binding(b, m.binding, l) or not anchored(b, m)
                or not dot(b, i, m) or not check_path(b, i, m, "") or not m.hit
                or tuple(b.site(i)["span"]) not in b.d.tokens[m.handle]
                or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]
                or t.words != [[("", prev), ("", full)], [("", short), ("", brief)]]):
            continue
        hit = t.match(quote(full), quote(brief))
        if hit and hit[1] == hit[2] == [1, 1] and combined(b, hit):
            yield hit


def run(b):
    for i in b.kind["Borrow"]:
        if b.reasons[i] or b.rows[i]["rule"] or not (chain := operand(b, i)):
            continue
        a, last, read = chain
        result = receiver(b, i, read)
        if result and (hit := only(receipts(b, i, result[0]))):
            b.record([i], [hit], "shared reference forwarded to the named parameter at its final use",
                     via=[a, last, *result[1]])
