"""Reserve a mutable reborrow, then activate it as a product operand.

The reference can enter a variant or the compiler's argument tuple
for a callable. A named assignment of Some needs a second receipt.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued
from rv3_calls import call
from rv3_contact import on_site
from rv3_inventory import region_points
from rv3_link_branch_products import condition, record
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject, unique_path
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_phases import returning, same_row
from rv3_link_prepared_refs import clause
from rv3_link_updates import dot
from rv3_members import assignment, source
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def entry(b, i):
    q = b.events[i]
    p = q["place"]
    l = p["local"]
    v = b.v[l]
    j = reference(b, i)
    if (j is None or not b.events[j]["auto_ref"] or not same_loan(b, q) or q["fields"]
            or p["projection"] != ["deref"] or not v["ref"] or v["copy_type"] or v["immutable_ref"]
            or not v["ty"].startswith("&mut ") or b.site(i) != b.site(j) or same_row(b, i) != [i]):
        return
    n = sole(b, j, {"Move"})
    if n is None or not path_to(b, j, n) or b.definition(n) != j:
        return
    sent = b.events[n]
    a = only(b.peers(sent["at"], "Assignment"))
    if (a is None or not noncopy(sent) or sent["fields"] or sent["place"] != q["store"]
            or sent["type"] != b.events[j]["type"] or erased(sent["type"]) != v["ty"]
            or (inputs(b, a) or {}).get(0) != n or b.site(a) != b.site(n)
            or b.site(a)["macros"] or b.site(a)["span"] != b.site(a)["callsite"]):
        return
    part = source(b, a, n, j)
    if (not part or part.read != i or part.activation is None or b.site(part.activation) != b.site(a)
            or tuple(sent["at"]) not in region_points(b.raw["indexed"].get(str(q["region"]), ""))):
        return
    return j, part.activation, n, a


def invocation(b, a, i):
    # The one written argument becomes the sole field of the tuple
    # passed in MIR slot 2. Resolve the closure or FnOnce argument too.
    s = sole(b, a, {"Move"})
    if s is None or b.definition(s) != a or not noncopy(b.events[s]) or not path_to(b, a, s):
        return
    c = call(b, s)
    if (not c or not c.written or c.written[-2:] != (1, "call") or b.site(a) != c.site
            or c.block.get("call_source") != "Normal" or c.args.get(2) != s or set(c.args) != {1, 2}
            or c.block["arguments"][1] != c.site or b.site(s) != c.site
            or b.events[s]["place"] != b.events[a]["place"] or b.events[s]["type"] != b.events[a]["type"]):
        return
    arg = c.argument(0)
    r = c.args[1]
    v = b.definition(r)
    mode = b.events[c.result].get("callable")
    if (not arg or list(arg[:2]) != b.site(i)["span"] or v is None or sole(b, v) != r
            or not path_to(b, v, r) or not b.events[r].get("move_out")
            or b.site(v)["span"] != list(c.written[6:8]) or c.block["arguments"][0] != b.site(v)
            or b.events[r]["type"] != b.events[v]["type"] or mode not in ("Fn", "FnOnce")
            or c.block["callee"] != "std::ops::" + mode + "::" + ("call" if mode == "Fn" else "call_once")):
        return
    if mode == "Fn":
        u = issued(b, v)
        if (u is None or reference(b, u) != v or b.events[u]["kind"] != "Shared"
                or not b.events[r]["copy_type"] or not erased(b.events[r]["type"]).startswith("&{closure@")
                or not b.events[r]["type"].endswith("}")):
            return
    else:
        u = using(b, v)
        if u is None or not noncopy(b.events[u]) or not noncopy(b.events[r]):
            return
    p = b.events[u]["place"]
    use = only(x for x in b.d.hir["use"] if x[4] == b.owner and x[:2] == c.written[6:8])
    end = returning(b, i, c)
    if (not use or end is None or p["projection"] or not b.root(p["local"]) == use[-1] == c.target()
            or list(use[5:7]) != b.v[p["local"]]["source"]["span"]):
        return
    return c, [s, u, v, r, c.result, end], "the closure" if mode == "Fn" else "this invocation"


def application(b, a, n, i):
    e = b.events[a]
    agg = e["aggregate"]
    if e["place"]["projection"] or erased(e["type"]) != b.v[e["place"]["local"]]["ty"]:
        return
    if agg["kind"] == "enum" and member(b, a, n) == tuple(b.site(i)["span"]):
        if (agg["arity"] == 1 and (agg["adt"], agg["name"], agg["variant"]) == ("Option", "Some", 1)
                and erased(e["type"]) == f"std::option::Option<{erased(b.events[n]['type'])}>"
                and b.scratch(e["place"]["local"])):
            return "Some", [], None
        if (agg["arity"] == 2 and written_row(b, n) < written_row(b, i)
                and inputs(b, a).keys() == {0, 1} and b.root(e["place"]["local"])):
            return "variant", [], None
    if (agg["kind"] == "tuple" and agg["arity"] == 1 and b.scratch(e["place"]["local"])
            and erased(e["type"]) == f"({erased(b.events[n]['type'])},)"
            and (proof := invocation(b, a, i))):
        c, via, what = proof
        return what, via, c


def caption(b, i, k, t, y, fn, kind):
    m = t.m
    actor = subject(b, i, m)
    if (not actor or actor != "*" + m.column or b.source(i) != m.column
            or tuple(b.site(i)["span"]) not in b.d.tokens[m.handle]
            or m.binding != y.m.binding or m.column != y.m.column or m.handle != y.m.handle
            or m.lane != y.m.lane or not dot(b, i, m) or not dot(b, k, y.m)):
        return
    if not all(seq for h in (t, y) for seq in h.words):
        return
    cue = t.words[0][0][0]
    if (not unique_path(b, i, m, cue) or not condition(b, k, y.m, cue)
            or not all(seq[0][0] == cue for h in (t, y) for seq in h.words)):
        return
    brief = "[Mm]utable borrow of " + quote(actor + " during construction.")
    if t is y and not fn and b.events[i]["at"] == [b.events[k]["at"][0], b.events[k]["at"][1] - 1]:
        direct = clause(t, cue, quote(f"Rust borrows {actor} mutably as the reference enters the new value."), brief)
        if direct:
            return actor, cue, [direct]
    start = clause(t, cue, quote(f"The new value needs a mutable reference to {actor}."),
                   quote(f"The new value needs a mutable borrow of {actor}."))
    active = clause(y, cue, quote(f"The mutable borrow of {actor} takes effect as the reference enters the new value."),
                    brief)
    if not start or not active:
        return
    hits = [start, active]
    if fn:
        send = clause(t, cue, quote(f"Rust reborrows {actor} mutably for argument 1 of {kind}."),
                      quote(f"Mutable reborrow of {actor} for argument 1 of {kind}."))
        close = clause(t, cue, quote(f"The mutable borrow of {actor} ends when {fn.target()} returns."),
                       quote(f"The mutable borrow of {actor} ends on return from {fn.target()}."))
        if not send or not close:
            return
        hits = [start, send, active, close]
    if t is y and not all(x[s][0] < y0[s][0] for x, y0 in zip(hits, hits[1:]) for s in (1, 2)):
        return
    if fn:
        other = only(r for r in b.lines[m.line] if r.m.role == "call" and r.m.handle == m.handle)
        if (not other or other.m.symbols != m.symbols or other.m.endpoints != m.endpoints
                or other.m.binding != m.binding or other.m.column != m.column or other.m.lane != m.lane
                or other.m.end != m.line or other.words != t.words or not on_site(b, i, other.m)
                or not on_site(b, k, other.m) or not on_site(b, fn.result, other.m)):
            return
        hits += [(other.target, ex, br) for _, ex, br in hits]
    return actor, cue, hits


def delivery(b, a, actor, cue):
    s = sole(b, a, {"Move"})
    if s is None or b.definition(s) != a or not path_to(b, a, s) or not noncopy(b.events[s]):
        return
    w = only(b.peers(b.events[s]["at"], "Assignment"))
    if w is None or using(b, w) != s:
        return
    e = b.events[w]
    edit = written(b, w)
    span = tuple(b.site(a)["span"])
    if (not edit or edit[-1] != "assign" or b.site(s) != b.site(w) or b.site(w)["macros"]
            or not list(edit[:2]) == b.site(w)["span"] == b.site(w)["callsite"] or e["repr"]["glue"]
            or b.events[s]["place"] != b.events[a]["place"] or b.events[s]["type"] != b.events[a]["type"]
            or erased(e["type"]) != erased(b.events[a]["type"])):
        return
    v = b.v[e["place"]["local"]]
    steps = e["place"]["projection"]
    if steps:
        if (steps[0] != "deref" or not v["ref"] or v["immutable_ref"] or not v["ty"].startswith("&mut ")
                or len(steps) > 2 or len(steps) == 1 and v["ty"][5:] != erased(e["type"])):
            return
    elif v["ty"] != erased(e["type"]):
        return
    if edit[10:12] != span:
        if (not edit[10] < span[0] < span[1] < edit[11]
                or b.d.source[span[1]:edit[11]].strip() != b"}" or edit[10:14] not in b.d.hir["block"]):
            return
    for t in b.participants[e["place"]["local"]]:
        m = t.m
        name = assignment(b, w, m, None)
        if (not name or m.column != name.lstrip("*") or not dot(b, w, m) or not condition(b, w, m, cue)
                or b.d.source[slice(*edit[6:8])].decode() != name
                or not only(x for x in b.d.hir["use"] if x[4] == b.owner
                            and edit[6] <= x[0] < x[1] <= edit[7]
                            and x[5:7] == (m.binding.start, m.binding.stop) and x[-1] == m.binding.name)):
            continue
        name = f"({name})" if name.startswith("*") else name
        tail = f"a mutable reference to {actor}"
        hit = clause(t, cue, quote(f"The Some payload of {name} receives {tail}."),
                     quote(f"Store {tail} in the Some payload of {name}."))
        if hit:
            yield [a, s, w], hit


def product_reservations(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (flow := entry(b, i)):
            continue
        j, k, n, a = flow
        use = application(b, a, n, i)
        if not use:
            continue
        kind, via, fn = use
        local = b.events[i]["place"]["local"]
        t, y = (only(t for t in b.participants[local] if t.m.role == "dot" and dot(b, pos, t.m)) for pos in (i, k))
        if not t or not y or not (seen := caption(b, i, k, t, y, fn, kind)):
            continue
        actor, cue, hits = seen
        ids = [i, j, k, n]
        if kind == "Some":
            receipt = only(delivery(b, a, actor, cue))
            if not receipt:
                continue
            extra, got = receipt
            # A projected write needs its own independent place caption.
            # The payload receipt identifies the constructor and transfer.
            if b.events[extra[-1]]["place"]["projection"]:
                via.append(extra.pop())
            ids.extend(extra)
            hits.append(got)
        record(b, ids, hits, "mutable reborrow activated by a product operand", [a, *via])
