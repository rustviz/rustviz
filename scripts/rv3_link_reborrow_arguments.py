"""A two-phase mutable reborrow in a written argument.

The receiver, if any, occupies another operand and has another activation.
A non-returning call has a terminator and arguments but no CallResult.
Neither form of evidence here says when the loan ends.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_contact import on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_issuance import paired, reference, subject
from rv3_link_phases import input_call, same_row
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_transfers import noncopy, using


def indirect(b, n, target):
    """The written callee is a copied fn pointer, before the reservation."""
    d = b.definition(n)
    if d is None or b.events[d]["k"] != "Assignment":
        return
    i = using(b, d)
    if i is None:
        return
    p, q, w = b.events[i], b.events[n], b.events[d]
    l = p["place"]["local"]
    if (p["k"] != "Copy" or p["move_out"] or not p["copy_type"] or p["place"]["projection"]
            or q["k"] != "Move" or not q["move_out"] or not q["copy_type"] or q["ordinal"] != 0
            or q["type"] != w["type"] or erased(p["type"]) != erased(w["type"])
            or b.v[l]["ty"] != erased(p["type"]) or not b.v[l]["arg"] or b.defs[l]
            or "fn(" not in w["type"] or not w["type"].endswith(" -> !")
            or sole(b, d) != n or b.site(i) != b.site(d) or b.site(i)["macros"]
            or not b.site(i)["span"] == b.site(i)["callsite"] == list(target)
            or not resolved_use(b, l, list(target), True)):
        return
    return [i, d, n]


def invocation(b, i, a, m):
    e = b.events
    read = e[m]
    block = b.blocks[read["at"][0]]
    site = b.site(m)
    pos = read["ordinal"]
    if (block["end"] != read["at"] or not block["real"] or block["cleanup"]
            or block.get("call_source") != "Normal" or read["op"] != "Call"
            or not noncopy(read) or read["type"] != e[a]["type"] or read["fields"]
            or read["place"] != e[a]["place"] or b.definition(m) != a
            or site["macros"] or site["callsite"] != site["span"]):
        return
    app = only(b.applications.get(tuple(site["span"]), ()))
    args = block["arguments"]
    if (not app or app[4] != b.owner or app[-2] != len(args) or app[2] != app[3] or not 1 <= pos <= len(args)
            or not app[0] <= app[6] < app[7] < app[1]):
        return
    op = {}
    for n in b.peers(read["at"], READS):
        j = e[n].get("ordinal")
        if j is None or e[n]["op"] != "Call" or j in op:
            return
        op[j] = n
    for j, arg in enumerate(args):
        h = only(x for x in b.d.hir["argument"] if x[4:7] == (*app[4:6], j))
        if (not h or not app[0] <= h[0] < h[1] <= app[1] or arg["macros"]
                or not arg["span"] == arg["callsite"] == list(h[:2])):
            return
    if (args[pos-1]["span"] != b.site(i)["span"] or op.get(pos) != m
            or not app[7] < args[pos-1]["span"][0]):
        return
    normal = [p for p in block["targets"] if not b.blocks[p[0]]["cleanup"]]
    if normal:
        c = input_call(b, a, m)
        if (not c or c.written != app or c.written_position(pos) != (1, 1) or app[-1] != "method"
                or pos != 2 or set(op) != {1, 2} or normal != [e[c.result]["successor"]]
                or not e[c.result]["unit"] or e[c.result]["type"] != "()"):
            return
        # Resolve the *other* reservation at this same call independently.
        arg = op[1]
        d = b.definition(arg)
        loan = only(k for k in b.kind["Reservation"] if reference(b, k) == d) if d is not None else None
        if (loan is None or e[loan]["loan"] == e[i]["loan"] or e[loan]["place"] == e[i]["place"]
                or e[loan]["at"][0] != e[i]["at"][0] or e[loan]["at"][1] >= e[i]["at"][1]
                or not noncopy(e[arg]) or input_call(b, d, arg) != c):
            return
        other = only(k for k in b.peers(read["at"], "Activation", e[loan]["place"])
                     if e[k]["loan"] == e[loan]["loan"])
        if other is not None and b.raw["loans"][e[other]["loan"]]["activate"] == read["at"]:
            return [loan, d, arg, other, c.result]
        return

    # There is no normal edge and no synthetic return receipt.
    if (app[-1] != "call" or block.get("method") or not block["targets"]
            or list(b.peers(read["at"], "CallResult")) or pos != 1
            or set(op)-{0} != set(range(1, len(args)+1))):
        return
    if 0 in op:
        extra = indirect(b, op[0], app[6:8])
        if (extra and not block.get("callee") and e[extra[0]]["at"][0] == e[i]["at"][0]
                and e[extra[0]]["at"] < e[i]["at"]):
            return extra
    elif (block.get("callee") and b.d.source[app[6]:app[7]].decode() == block["callee"]
          and only(v for v in b.d.bodies.values() if v["name"] == block["callee"]
                   and sum(w["arg"] for w in v["vars"]) == len(args) and v["vars"][0]["ty"] == "!")):
        return []


def prepared(b, i):
    e = b.events
    q = e[i]
    p = q["place"]
    l = p["local"]
    if (b.body != b.owner or q["k"] != "Reservation" or q["loan"] is None or not b.root(l) or same_row(b, i) != [i]
            or not p["projection"] or p["projection"][-1] != "deref"
            or len(p["projection"]) != len(q["fields"]) + 1 or len(q["fields"]) > 1):
        return
    a = reference(b, i)
    if a is None or not e[a]["auto_ref"] or e[a]["unsize_slice"] or b.site(a) != b.site(i):
        return
    m = sole(b, a, {"Move"})
    active = only(k for k in b.kind["Activation"] if e[k]["loan"] == q["loan"])
    if m is None or active is None:
        return
    at = e[m]["at"]
    if (at[0] != q["at"][0] or at[1] <= q["at"][1] or e[active]["at"] != at
            or e[active]["place"] != p or b.site(active) != b.site(m)
            or b.raw["loans"][q["loan"]]["activate"] != at
            or tuple(at) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))
            or any(k["at"][0] == at[0] and q["at"] < k["at"] <= at and k["place"]["local"] == l
                   and k["k"] not in ("Activation", "LoanEnd") for k in e)):
        return
    via = invocation(b, i, a, m)
    if via is None:
        return
    if q["fields"]:
        orig = only(b.defs[l])
        if orig is None or not b.reaches(orig, i) or b.v[l]["ref"]:
            return
        via.append(orig)
    else:
        v = b.v[l]
        last = only(b.peers(q["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if (last is None or e[last]["also_defines"] or b.site(last) != b.site(i)
                or not v["ref"] or v["immutable_ref"] or v["copy_type"]
                or erased(e[a]["type"]) != v["ty"] or outcomes(b, at[0])):
            return
        origin = (only(n for n in b.kind["Parameter"] if e[n]["place"] == e[last]["place"])
                  if v["arg"] and not b.defs[l] else only(b.defs[l]))
        if (origin is None or e[origin]["place"] != e[last]["place"] or not b.reaches(origin, i)
                or (e[origin]["k"] == "Parameter") != v["arg"]):
            return
        via.extend([last, origin])
    return (i, a, active, m), via


def trigger(b, cuts, t):
    i, _, activate, _ = cuts
    l = b.events[i]["place"]["local"]
    mark = t.m
    label = subject(b, i, mark, roles=("dot", "call"))
    if (not label or label != "*" + mark.column or mark.lane or not anchored(b, mark)
            or mark.symbols[0].partition("@")[0] != mark.column or mark.symbols[1]
            or not all(on_site(b, n, mark) for n in cuts)):
        return
    x, z = b.site(i)["span"]
    if b.events[i]["fields"]:
        span = (z-len(b.events[i]["fields"][0].encode()), z)
        h = only(h for h, col in b.d.columns.items() if col == b.root(l) and b.binding(mark, h) == mark.binding)
        if (h is None or (x, span[0]-1) not in b.d.tokens.get(h, set())
                or span not in b.d.tokens.get(mark.handle, set())
                or b.source(i) != mark.column):
            return
        hit = paired(b, i, t, "[Tt]" + quote(f"his call borrows {label} mutably."),
                     "[Mm]" + quote(f"utable borrow of {label} for the call."))
        if hit and all(len(seq) == 1 and seq[0][0] and check_path(b, activate, mark, seq[0][0]) for seq in t.words):
            return hit
        return
    if (x, z) not in b.d.tokens.get(mark.handle, set()):
        return
    full, brief = [], []
    name = b.root(l)
    if b.v[l]["arg"]:
        full.extend([f"The call needs a mutable reference to {label}.",
                     f"This is the last direct use of the caller’s reference in {name}."])
        brief.extend([f"The call needs mutable access to {label}.", f"Last direct use of parameter {name}."])
    else:
        full.append(f"This is the last direct use of the reference in {name}.")
        brief.append(f"Last direct use of {name}.")
    full.append(f"This call borrows {label} mutably.")
    brief.append(f"Mutable borrow of {label} for the call.")
    if mark.words == [" ".join(full), " ".join(brief)]:
        return t.match(list(map(quote, full)), list(map(quote, brief)))


def reborrow_arguments(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (proof := prepared(b, i)):
            continue
        cuts, via = proof
        l = b.events[i]["place"]["local"]
        t = only(t for t in b.participants[l] if dot(b, i, t.m) and subject(b, i, t.m))
        if not t:
            continue
        other = only(x for x in b.lines[t.m.line] if x.m.role == "call" and x.m.handle == t.m.handle)
        if (not other or t.words != other.words or t.m.symbols != other.m.symbols
                or t.m.binding != other.m.binding or t.m.endpoints != other.m.endpoints):
            continue
        hits = [trigger(b, cuts, x) for x in (t, other)]
        if all(hits):
            b.record(cuts, hits, "two-phase reborrow of a written call argument", via=via)
