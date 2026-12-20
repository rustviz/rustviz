"""The last Ref taken from an indexing result, into a binding or _0.

The loan supplying Index and any intermediate scratch references are
premises only. The receipt itself must identify the reborrow in both
styles, on the correct lane, on the instruction or its exact operator.
"""
from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_calls import call
from rv3_contact import column, on_site, qualifier
from rv3_inventory import region_points
from rv3_link_index import subscript
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import receives, typed
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import LEND, only, quote
from rv3_transfers import using


def named_use(b, l, span):
    """Unique definition, exact HIR use and no second whole assignment."""
    name = b.root(l)
    v = b.v[l]
    if (not name or v["guard_ref"] or not v["user"] or v["source"]["macros"]
            or sum(1 for n in range(len(b.v)) if b.root(n) == name) != 1
            or sum(not b.events[n]["place"]["projection"] for n in b.defs[l]) != int(not v["arg"])):
        return
    site = tuple(v["source"]["span"])
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == span)
    token = only(h for h in b.d.hir["definition"] if h[4] == b.owner
                 and site[0] <= h[0] < h[1] <= site[1] and h[-1] == name)
    if (use and token and use[5:7] == token[:2] and use[-1] == name
            and b.d.source[slice(*span)].decode() == name):
        return name


def exact_key(b, q):
    a, z = q.op[10:12]
    source = b.d.source[a:z].decode()
    i = call(b, q.result).args.get(2)
    if i is None:
        if source.isascii() and source.isdigit():
            return source, []
        return
    n = b.definition(i)
    if n is None:
        return
    e = b.events[n]
    if e["type"] == "usize":
        k = using(b, n)
        if k is None:
            return
        r = b.events[k]
        l = r["place"]["local"]
        use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == (a, z))
        if (r["k"] == "Copy" and r["copy_type"] and r["type"] == b.v[l]["ty"] == "usize"
                and not r["place"]["projection"] and use and b.site(k)["span"] == [a, z]
                and b.v[l]["source"]["span"] == list(use[5:7])
                and not any(b.events[x]["k"] in LEND and b.events[x]["kind"] != "Shared" for x in b.users[l])
                and named_use(b, l, (a, z)) == source):
            return source, [k]
        return
    # A RangeFull or a single literal bound. The desugared MIR
    # aggregate, constant position and written operand must agree.
    agg = e.get("aggregate")
    if (not agg or e["op"] != "Aggregate" or b.site(n)["lowering"] != ["Desugaring(RangeExpr)"]
            or agg["kind"] != "struct" or agg["variant"] != 0 or agg["name"] != agg["adt"]):
        return
    if (source == ".." and e["type"] == "std::ops::RangeFull" and agg["adt"] == "RangeFull"
            and not agg["arity"] and not agg["constants"] and not agg["fields"]):
        return source, []
    if (e["type"] == "std::ops::RangeFrom<usize>" and agg["adt"] == "RangeFrom"
            and agg["arity"] == 1 and agg["constants"] == [0] and agg["fields"] == ["start"]
            and source.isascii() and source.endswith("..") and source[:-2].isdigit()
            and only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == (a, z - 2))):
        return source, []


def receiver(b, q, *, nested=True):
    via, index = typed(b, q), exact_key(b, q)
    if not via or not index or b.rows[q.result]["lane"] != "normal":
        return
    key, extra = index
    path = [q.loan, *via, *extra]
    r = b.events[q.loan]
    l = r["place"]["local"]
    steps = r["place"]["projection"]
    span = q.op[6:8]
    base = b.d.source[slice(*span)].decode()
    ty = erased(b.events[q.stage]["type"]).removeprefix("&").removeprefix("mut ")
    if (not (ty.startswith("std::vec::Vec<") or ty in {"std::string::String", "str"})
            or b.source(q.loan) != base or b.site(q.loan)["macros"]):
        return
    if b.root(l):
        root = span
        if r["fields"]:
            if (len(r["fields"]) != 1 or steps[:1] != ["deref"] or len(steps) not in (2, 3)
                    or not isinstance(steps[1], dict) or "field" not in steps[1]
                    or steps[2:] not in ([], ["deref"]) or not b.v[l]["ref"]):
                return
            field = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == span)
            if (not field or str(field[-1]) != r["fields"][0]
                    or base != b.root(l) + "." + str(field[-1])):
                return
            root = field[6:8]
        elif (steps not in ([], ["deref"]) or bool(steps) != b.v[l]["ref"]
              or b.v[l]["ty"].removeprefix("&").removeprefix("mut ") != ty):
            return
        if not named_use(b, l, root):
            return
        return f"{base}[{key}]", l, base, path
    # A temporary can be produced by a normal call or by the
    # preceding overloaded index in the same expression.
    if not b.scratch(l) or r["fields"] or not nested:
        return
    made = only(b.defs[l])
    if (made is None or b.events[made]["k"] != "CallResult" or sole(b, made) != q.loan
            or b.events[made]["place"] != dict(local=l, projection=[])
            or erased(b.events[made]["type"]) != b.v[l]["ty"]):
        return
    if steps == ["deref"]:
        parent = subscript(b, made)
        if (parent and parent.mutable == q.mutable and parent.op[:2] == span
                and b.v[l]["ty"] == erased(b.events[q.stage]["type"])
                and (orig := receiver(b, parent, nested=False)) and orig[0] == base):
            return f"{base}[{key}]", orig[1], orig[2], [*orig[3], *path]
        return
    c = call(b, made)
    if (not steps and c and c.result == made and c.written and c.written[-1] == "call"
            and c.written[:2] == span and c.block["call_source"] == "Normal"
            and not c.block.get("method") and not c.args and b.v[l]["ty"] == ty
            and b.site(made) == b.site(q.loan) and not b.site(made)["lowering"]):
        return f"{base}[{key}]", None, base, [made, *path]


def chain(b, q):
    """Every disambiguating reference has the same type and address."""
    k = q.result
    seen = set()
    via = []
    while k not in seen:
        seen.add(k)
        j = sole(b, k, {"Borrow"})
        if j is None:
            return
        r = b.events[j]
        w = issue_store(b, j)
        l = r["store"]["local"]
        v = b.v[l]
        s = b.site(j)
        a, z = s["span"]
        if (w is None or issued(b, w) != j or only(b.peers(r["at"], LEND)) != j
                or r["place"] != dict(b.events[k]["place"], projection=["deref"])
                or r["fields"] or r["store"]["projection"] or r["kind"] != b.events[q.loan]["kind"]
                or not same_loan(b, r) or not v["ref"] or v["copy_type"] == q.mutable
                or v["immutable_ref"] == q.mutable or v["ty"] != erased(b.events[q.result]["type"])
                or erased(b.events[w]["type"]) != v["ty"] or b.events[w]["place"] != r["store"]
                or s != b.site(w) or s["macros"] or s["lowering"] or s["span"] != s["callsite"]
                or not a < q.op[0] < q.op[1] == z or b.d.source[a:q.op[0]].strip() != (b"&mut" if q.mutable else b"&")
                or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (a, z))
                or b.rows[j]["lane"] != "normal" or b.rows[w]["lane"] != "normal" or contrary(b, j)):
            return
        regions = b.raw["inferred" if r["loan"] is None else "indexed"]
        if (tuple(r["at"]) not in region_points(regions.get(str(r["region"]), ""))
                or r["loan"] is None and any(x["at"] == r["at"] for x in b.raw["loans"])):
            return
        if l == 0 or b.root(l):
            return j, w, l, via
        if reference(b, j) != w:
            return
        via.extend([j, w])
        k = w


def readings(b, q, root, label, j, w, l):
    how = "a mutable" if q.mutable else "an immutable"
    if l:
        data = only(receives(b, q))
        if not data or data[3] != [j, w]:
            return
        holder, (target, *_), cue, _ = data
        t = b.by_target[target]
        yield (t, [quote(f"{holder} now holds {how} reference.")],
               [quote(f"{holder} gets {how} reference.")], cue)
    elif root is not None:
        for t in b.overlays[0, root]:
            m = t.m
            if (m.role != "arrow" or m.end != m.line or m.endpoints[1] is not None or not m.hit
                    or m.symbols[1] != "caller" or not on_site(b, j, m)
                    or column(b, root, m, 0, field=True) != label
                    or not binding(b, b.binding(m, m.endpoints[0]), root)):
                continue
            loan = b.events[q.loan]
            indirect = loan["fields"] and loan["place"]["projection"][-1:] == ["deref"]
            owner = ("*" if indirect else "") + label
            text = quote(f" {how} reference into {owner}.")
            yield t, ["[Tt]his function returns" + text], ["[Rr]eturn" + text], None
        if q.mutable and not b.root(b.events[q.loan]["place"]["local"]):
            for t in b.participants[root]:
                m = t.m
                if (m.hit and dot(b, j, m) and anchored(b, m) and binding(b, m.binding, root)
                        and column(b, root, m) == label):
                    yield t, [], [], None


def statement(b, q, item, root, label, j, w, l):
    for t, full, brief, cue in readings(b, q, root, label, j, w, l):
        m = t.m
        if b.d.stroke_lanes.get(m.id, m.lane) != m.lane:
            continue
        if full:
            full.append(quote(f"Rust reborrows the reference to {item} returned by indexing."))
            brief.append(quote(f"Reborrow of the reference to {item}."))
        else:
            full.append("[Tt]" + quote(f"his function returns a mutable reference to {item} by reborrowing the result of indexing."))
            brief.append("[Rr]" + quote(f"eturn a mutable reference to {item} (a reborrow)."))
        hit = t.match(full, brief, context=qualifier(b, j))
        prefix = agreement(t, hit)
        if prefix in (None, "On this path, ") or cue is not None and cue != prefix:
            continue
        if not unique_path(b, j if q.op[2] == q.op[3] else q.result, m, prefix):
            continue
        yield hit


def run(b):
    for n in b.kind["CallResult"]:
        q = subscript(b, n, nested=True, split=True)
        if not q or not (target := chain(b, q)) or not (origin := receiver(b, q)):
            continue
        item, root, label, path = origin
        j, w, l, via = target
        missing = [k for k in (j, w) if not b.reasons[k] and not b.rows[k]["rule"]]
        if missing and (hit := only(statement(b, q, item, root, label, j, w, l))):
            b.record(missing, [hit], "reborrow of the indexed result by the recipient",
                     via=[*path, *via, j, w])
