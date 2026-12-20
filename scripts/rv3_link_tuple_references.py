"""A tuple of borrows distributed to a pair of bindings.

The arrow can distinguish two identical starts even on a shared source.
Read the exact pair, in order, from the initializer through both field
reads. An immutable receipt alone does not state a hidden field copy.
"""
from rv3_borrows import erased, mut_required
from rv3_contact import anchors, column, on_site, ref_kind
from rv3_destruction import ord_name
from rv3_link_destructure import alternatives
from rv3_link_issuance import subject
from rv3_link_offers import member
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_selected_products import paths
from rv3_link_selected_refs import start
from rv3_link_updates import dot
from rv3_link_variant_refs import origins
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_receipts import inputs
from rv3_transfers import using


def pattern(b, local):
    v = b.v[local]
    starts = b.defs[local]
    if (len(starts) not in (1, 2) or not b.scratch(local) or v.get("product_fields") != 2
            or v["needs_drop"] or not v["ty"].startswith("(") or v["source"]["macros"]):
        return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == tuple(v["source"]["span"]))
    if (not init or not init[8] == init[9] == init[2] == init[3] or init[11] >= init[0]
            or v["source"]["callsite"] != list(init[:2])):
        return
    names = sorted(h for h in b.d.hir["definition"] if h[4] == b.owner and init[10] < h[0] < h[1] < init[11])
    if len(names) != 2 or names[0][-1] == names[1][-1]:
        return
    raw = b.d.source[init[10]:init[11]]
    if b"".join(raw.split()) != b"(" + b",".join(d[-1].encode() for d in names) + b")":
        return
    arms = paths(b, starts, init) if len(starts) == 2 else [(starts[0], (), "")]
    if not arms:
        return
    options = []
    for i, _, cue in arms:
        w = b.events[i]
        shape = w.get("aggregate")
        args = inputs(b, i)
        s = b.site(i)
        span = tuple(s["span"])
        expr = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == span)
        if (not args or w["k"] != "Assignment" or w["place"] != dict(local=local, projection=[])
                or w["fields"] or w["unsize_slice"] or w["successor"] is not None or w["repr"]["glue"]
                or erased(w["type"]) != v["ty"] or not expr or expr[6:] != ("tuple", 2)
                or not shape or shape["kind"] != "tuple" or shape["arity"] != 2
                or shape["constants"] not in ([], [1]) or s["macros"] or s["callsite"] != list(span)
                or not cue and (span != init[:2] or outcomes(b, w["at"][0]))):
            return
        options.append((i, args, cue))
    if any(q.keys() != options[0][1].keys() for _, q, _ in options):
        return
    return init, names, options


def field(b, local, init, name, reads, pos):
    n = reads[pos]
    r = b.events[n]
    put = only(b.peers(r["at"], "Assignment"))
    span = name[:2]
    if (put is None or using(b, put) != n or r["ordinal"] != 0 or r["op"] != "Use"
            or r["place"] != dict(local=local, projection=[dict(field=pos)]) or r["fields"] != [str(pos)]
            or not alternatives(b, local, n, b.defs[local], sibling=lambda k: k in reads[:pos])
            or b.site(n) != b.site(put) or tuple(b.site(n)["span"]) != span or b.site(n)["macros"]):
        return
    w = b.events[put]
    l = w["place"]["local"]
    v = b.v[l]
    pat = v.get("pattern")
    copy = v["copy_type"]
    if (not pat or not v["user"] or not b.root(l) or v["guard_ref"] or v["source"] != b.site(put)
            or pat["span"] != list(init[10:12]) or pat["macros"] or pat["lowering"]
            or w["place"]["projection"] or w["fields"] or w["successor"] or w["unsize_slice"]
            or only(b.defs[l]) != put or not erased(r["type"]) == erased(w["type"]) == v["ty"]
            or w["repr"] != r["repr"] or r["copy_type"] != copy or bool(r["move_out"]) == copy
            or r["k"] != ("Copy" if copy else "Move")):
        return
    return put, l


def arrow(b, site, m, cue):
    n = site.read
    p = b.events[n]["place"]
    if p["projection"]:
        return
    for t, src in anchors(b, p["local"]):
        d = t.m
        if (d.lane or not dot(b, n, d) or not anchored(b, d) or subject(b, n, d) != src
                or d.symbols[0].partition("@")[0] != src or not check_path(b, n, d, cue)):
            continue
        kind = site.what
        req = kind == "mutable" and mut_required(b, d, p)
        explain = f" (requires mut on {src})" if req else ""
        brief = f", requires mut on {src}" if req else ""
        ex = "[Tt]" + quote(f"he {kind} borrow of {src} starts here{explain}.")
        br = quote(f"{src} borrowed ({kind}{brief}).")
        for u in b.lines[m.line]:
            a = u.m
            if (a.role != "arrow" or a.lane or a.line != a.end or not on_site(b, n, a)
                    or a.symbols != (d.symbols[0], m.symbols[0]) or a.endpoints != (d.handle, m.handle)
                    or b.binding(a, d.handle) != d.binding or b.binding(a, m.handle) != m.binding):
                continue
            hit = u.match(ex, br)
            if agreement(u, hit) == cue:
                yield site.given + src, hit


def receipt(b, init, pos, read, put, l, choices, t, name):
    m = t.m
    v = b.v[l]
    kind = ref_kind(v)
    if (not kind or v["copy_type"] != (kind == "immutable") or not dot(b, put, m) or m.lane
            or name != column(b, l, m) or name != m.column or m.symbols[0].partition("@")[0] != name
            or not anchored(b, m) or b.d.decls.get(m.binding) != init[6:10]
            or b.site(put)["span"] != [m.binding.start, m.binding.stop]):
        return
    noun = ("a " if kind == "mutable" else "an ") + kind + " reference"
    ex = [f"{name} now holds {noun}."]
    br = [f"{name} gets {noun}."]
    ids, hits, via = [put], [], []
    moves = kind == "mutable"
    if moves:
        ids.append(read)
        part = f"Move from the {ord_name(pos)} field of a temporary tuple."
        ex.append(part)
        br.append(part)
    else:
        via.append(read)
    prefixes = [""] * len(ex)
    for i, args, cue in choices:
        j = args[pos]
        span = member(b, i, j)
        if (not span or b.site(j) != b.site(i) or not on_site(b, i, m)
                or erased(b.events[j]["type"]) != v["ty"]
                or not only(r for r in b.d.hir["address"] if r[4] == b.owner and r[:2] == span)):
            return
        k = only(origins(b, j, span) or ())
        site = start(b, put, init, j, k) if k is not None else None
        if not site or site.indirect or site.what != kind or b.events[k]["auto_ref"]:
            return
        pair = only(arrow(b, site, m, cue))
        if not pair:
            return
        label, begin = pair
        via.append(site.read)
        hits.append(begin)
        if moves:
            ids.append(j)
        else:
            via.append(j)
        if not cue and len(args) == 2:
            ids.append(k)
        else:
            via.append(k)
        prefixes.append(cue)
        ex.append(f"{name} receives {label}.")
        br.append(("store" if cue else "Store") + f" {label} in {name}.")
    if m.words != [" ".join(a + z for a, z in zip(prefixes, seq, strict=True)) for seq in (ex, br)]:
        return
    hit = t.match(list(map(quote, ex)), list(map(quote, br)),
                  context=lambda m, seq, i, size: [a for a, _ in seq] == prefixes)
    if hit:
        return ids, [*hits, hit], via, moves


def prove(b, local, init, names, choices):
    reads = [n for n in b.users[local] if b.events[n]["k"] in READS]
    if len(reads) != 2 or reads != b.users[local]:
        return
    ids, hits, via, types = [], [], [], []
    complete = True
    for pos, name in enumerate(names):
        end = field(b, local, init, name, reads, pos)
        if not end:
            return
        put, l = end
        types.append(b.v[l]["ty"])
        if pos not in choices[0][1]:
            if b.v[l]["ref"]:
                return
            complete = False
            continue
        part = only(p for t, label in anchors(b, l) if name[-1] == label and
                    (p := receipt(b, init, pos, reads[pos], put, l, choices, t, label)))
        if not part:
            return
        keys, refs, facts, moved = part
        ids.extend(keys)
        hits.extend(refs)
        via.extend(facts)
        complete &= moved
    if b.v[local]["ty"] != "(" + ", ".join(types) + ")" or len(set(x[0] for x in hits)) != len(hits):
        return
    (ids if complete else via).extend(b.defs[local])
    if not any(b.reasons[q] or b.rows[q]["rule"] for q in ids):
        b.record(ids, hits, "tuple references matched to pattern bindings", via=via)


def tuple_references(b):
    for i in b.kind["Assignment"]:
        e = b.events[i]
        shape = e.get("aggregate")
        if not shape or shape["kind"] != "tuple" or shape["arity"] != 2:
            continue
        local = e["place"]["local"]
        if b.defs[local] and b.defs[local][0] == i and (data := pattern(b, local)):
            prove(b, local, *data)
