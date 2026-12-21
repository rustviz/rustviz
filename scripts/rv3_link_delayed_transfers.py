"""A conditional move or copy prepares the value for a later let binding.

Tie the two receipt sentences to one supplying arrow and HIR expression.
Only the destination write is covered here. A move out of a field, for
example, still needs its own evidence of the change at the source.
"""
from rv3_borrows import erased, issued
from rv3_contact import access_name, column, on_site
from rv3_link_branch_products import condition
from rv3_link_deref import includes
from rv3_link_initializers import destination
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import arrow_phrase, noncopy, payload, read_phrase, using


def supply(b, i):
    n = using(b, i)
    if n is None:
        return
    r, w = b.events[n], b.events[i]
    p, dst = r["place"], w["place"]
    l, k = p["local"], dst["local"]
    v, u = b.v[l], b.v[k]
    site = b.site(n)
    if (not b.root(k) or not b.root(l) or k == l or v["guard_ref"] or u["guard_ref"]
            or not u["user"] or not v["user"] or dst["projection"] or w["fields"]
            or site != b.site(i) or site["macros"] or site["callsite"] != site["span"]
            or w["successor"] or w["unsize_slice"] or r["copy_type"] != u["copy_type"]
            or not erased(r["type"]) == u["ty"] == erased(w["type"])
            or not r["repr"]["glue"] == w["repr"]["glue"] == u["needs_drop"]):
        return
    if r["copy_type"]:
        if r["k"] != "Copy" or r["move_out"] or u["needs_drop"] or u["ref"] != u["immutable_ref"]:
            return
    elif not noncopy(r) or u["ty"] != "std::string::String" or not u["needs_drop"]:
        return
    path = p["projection"]
    if not path:
        if (r["fields"] or v["ty"] != u["ty"] or v["ref"] != u["ref"]
                or v["copy_type"] != u["copy_type"] or v["needs_drop"] != u["needs_drop"]):
            return
    elif (len(path) != 1 or not isinstance(path[0], dict) or "field" not in path[0]
          or len(r["fields"]) != 1 or v["ref"]):
        return
    if only(j for j in b.defs[k] if b.site(j)["callsite"] == site["span"]) != i:
        return
    if any(q != i and written_row(b, q) == written_row(b, i)
           and (j := using(b, q)) is not None and b.events[j]["place"] == p for q in b.defs[k]):
        return
    return n, l, k


def owner(b, key, n):
    """A guard can introduce a second MIR local for one HIR binding.

    On success the move is from the owning value, never its guard view.
    Resolve the pair by the very same projected payload and arm.
    """
    token = key.start, key.stop
    found = b.d.by_definition.get((b.body, *token))
    l = key.local
    if found == key:
        return True
    if (not found or found.body != b.body or found.name != key.name or l == found.local
            or (found.start, found.stop) != token or not b.v[found.local]["guard_ref"]
            or not b.v[found.local]["immutable_ref"] or b.v[l]["ty"] != "std::string::String"):
        return False
    i = only(b.defs[l])
    j = only(b.defs[found.local])
    if (i is None or j is None or b.events[i]["place"] != b.events[n]["place"] or not b.reaches(i, n)
            or b.events[j]["op"] != "Ref" or not b.site(i) == b.site(j)
            or tuple(b.site(i)["span"]) != token or b.site(i)["macros"]):
        return False
    read = using(b, i)
    loan = only(b.peers(b.events[j]["at"], "Borrow"))
    if read is None or loan is None:
        return False
    q, r = b.events[loan], b.events[read]
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match"
               and h[11] <= key.start < key.stop <= h[12] and h[:2] == tuple(b.site(n)["span"]))
    return (leg and q["place"] == r["place"] and q["store"] == b.events[j]["place"]
            and q["kind"] == "Shared" and noncopy(r) and r["type"] == b.events[n]["type"]
            and b.events[i]["at"][0] == b.events[n]["at"][0] and b.events[i]["at"] < b.events[n]["at"])


def source(b, n, key, h, src):
    a, z = b.site(n)["span"]
    e = b.events[n]
    use = only(r for r in b.d.hir["use"] if r[0] == a and r[1] <= z and r[4] == b.owner
               and r[5:7] == (key.start, key.stop) and r[-1] == key.name)
    root = only(j for j, name in b.d.columns.items() if name == b.d.columns[h].partition(".")[0]
                and use and use[:2] in b.d.tokens[j] and (key.start, key.stop) in b.d.tokens[j])
    if (not root or key.local != e["place"]["local"] or key.name != b.root(key.local)
            or not owner(b, key, n)
            or not only(q for q in b.d.hir["definition"] if q[:2] == (key.start, key.stop)
                        and q[4] == b.owner and q[-1] == key.name)):
        return False
    if not e["fields"]:
        return root == h and use[1] == z and b.source(n) == key.name
    field = e["fields"][0]
    member = e["place"]["projection"][0]["field"]
    return (b.d.members[key].get((member,)) == field and src == b.d.columns[root]+"."+field
            and b.source(n) == key.name+"."+field and (use[1]+1, z) in b.d.tokens[h])


def timing(b, i, k, t):
    key = t.m.binding
    v = b.v[k]
    pat = v.get("pattern")
    if (not key or not pat or pat["macros"] or v["source"]["macros"]
            or not pat["span"] == pat["callsite"] == v["source"]["span"] == v["source"]["callsite"]
            or not anchored(b, t.m) or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(r for r in b.d.hir["binding"] if r[:2] == (key.start, key.stop)
                        and r[4:6] == (key.name, "ref" if v["immutable_ref"] else "value"))):
        return
    x, y = b.site(i)["span"]
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == tuple(pat["span"])
                and h[6:10] == b.d.decls.get(key) and h[6] <= h[10] < h[11] < h[0] <= x < y <= h[1] <= h[7]
                and h[8] <= t.m.line < h[9] and destination(b, k, t, h))
    if decl:
        return only(line for line, row in b.d.physical.items() if row == decl[9])


def whole(b, n, t, src, dst, cue):
    """Whole sources here are a selected payload or a local shared loan.

    Do not replace a proof that requires visible loss by an assignment
    proof if that loss disappears. Check the source on its own dot too.
    """
    e = b.events[n]
    l = e["place"]["local"]
    i = only(b.defs[l])
    if (i is None or not b.reaches(i, n) or b.events[i]["place"] != e["place"]
            or not dot(b, n, t.m) or not anchored(b, t.m) or not condition(b, n, t.m, cue)
            or t.m.symbols[1] or column(b, l, t.m) != src):
        return
    if noncopy(e):
        j = using(b, i)
        chosen = payload(b, j) if j is not None else None
        if (not chosen or chosen[1] or chosen[2]["name"] != "Some" or chosen[2]["arity"] != 1
                or chosen[3] or chosen[4] or not noncopy(b.events[j]) or b.site(i) != b.site(j)
                or b.events[i]["type"] != e["type"] or b.events[j]["type"] != e["type"]
                or b.v[b.events[j]["place"]["local"]]["ty"] != "std::option::Option<std::string::String>"):
            return
        return clause(t, cue, [quote(f"{src}’s resource has moved to {dst}."), quote(f"You can’t use {src}.")],
                      [quote(f"{src} moved to {dst}."), quote("Unusable.")])
    j = issued(b, i)
    last = only(a for a in b.kind["ReferenceLastUse"] if b.events[a]["place"] == e["place"]
                and b.events[a]["at"] == e["at"])
    if (j is None or last is None or not b.v[l]["immutable_ref"] or b.events[last]["also_defines"]
            or b.events[j]["kind"] != "Shared" or not includes(b, j, n)):
        return
    return clause(t, cue, "[Tt]his is the last direct use of the current reference in " + quote(src + "."),
                  "[Ll]ast direct use of the current reference in " + quote(src + "."))


def link(b, i, n, l, k, a):
    m = a.m
    if (m.role != "arrow" or m.lane or m.line != m.end or not on_site(b, n, m)
            or m.binding or m.column or m.handle or m.endpoints[0] == m.endpoints[1]):
        return
    src, dst = access_name(b, n, m, 0), column(b, k, m, 1)
    left, right = (b.binding(m, h) for h in m.endpoints)
    if (not src or not dst or not left or not right or tuple(b.d.columns.get(h) for h in m.endpoints) != tuple(s.partition("@")[0] for s in m.symbols)
            or not source(b, n, left, m.endpoints[0], src)):
        return
    sent = a.match(*arrow_phrase(b, n, src, dst))
    cue = agreement(a, sent)
    if not cue or cue == "On this path, " or not condition(b, n, m, cue):
        return
    t = only(t for t in b.participants[k] if t.m.binding == right and t.m.handle == m.endpoints[1]
             and t.m.symbols == (m.symbols[1], "") and column(b, k, t.m) == dst
             and dot(b, i, t.m) and condition(b, i, t.m, cue))
    if not t:
        return
    end = timing(b, i, k, t)
    if not end:
        return
    tail = read_phrase(b, n, src) + f" once the let ends on L{end}."
    if noncopy(b.events[n]):
        ex = f"The value for {dst} comes from moving {src}."
        br = f"Move {src} for {dst}."
    else:
        ex = f"This prepares a copy of {src} for {dst} before binding."
        br = f"{dst} gets a copy of {src} at binding."
    receipt = t.match([quote(dst+" holds "+tail), quote(ex)], [quote(dst+" gets "+tail), quote(br)],
                      context=lambda mark, seq, j, width: seq[j][0] == cue and not seq[j+1][0])
    if receipt and agreement(t, receipt) == cue:
        if b.events[n]["place"]["projection"]:
            return [sent, receipt]
        start = only(h for u in b.participants[l] if u.m.binding == left and u.m.handle == m.endpoints[0]
                     and u.m.symbols == (m.symbols[0], "") and (h := whole(b, n, u, src, dst, cue)))
        if start:
            return [sent, receipt, start]


def delayed_transfers(b):
    for i in b.kind["Assignment"]:
        if b.reasons[i] or b.rows[i]["rule"]:
            continue
        match = supply(b, i)
        if match:
            n, l, k = match
            proof = only(r for a in b.overlays[1, k] if (r := link(b, i, n, l, k, a)))
            if proof:
                b.record([i], proof, "conditional transfer into the enclosing let", via=[n])
