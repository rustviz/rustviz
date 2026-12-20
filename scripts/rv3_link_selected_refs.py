"""The reference is selected inside the Some constructor.

Read the single assignment after the join. Every defining arm must
supply its own named reference to that exact payload.
"""
from rv3_arguments import sole
from rv3_borrows import erased, mut_required
from rv3_contact import anchors, resolved_use
from rv3_link_branch_products import condition, copied, live, record
from rv3_link_destructure import alternatives
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference, subject
from rv3_link_patterns import path_to, positional
from rv3_link_prepared_refs import anchored, clause
from rv3_link_updates import dot
from rv3_members import position, source
from rv3_observe import READS, LEND, only, quote
from rv3_transfers import using
from rv3_writes import written


def assignment(b, put):
    w = b.events[put]
    l = w["place"]["local"]
    if (w["place"]["projection"] or w["fields"] or not b.root(l) or b.v[l]["guard_ref"]
            or w["unsize_slice"] or w["successor"] is not None or not w["type"].startswith("std::option::Option<&")):
        return
    n = using(b, put)
    if n is None:
        return
    a = b.definition(n)
    if a is None or not (q := positional(b, a)) or q.shape["name"] != "Some" or q.shape["kind"] != "enum":
        return
    h = written(b, put)
    r, v = b.events[n], b.events[a]
    where = b.v[q.local]["source"]
    if (not h or h[-1] != "assign" or h[2] != h[3] or h[6] != h[0] or h[11] != h[1]
            or b.site(put)["macros"] or b.site(n) != b.site(put) or where["macros"]
            or not b.site(put)["span"] == b.site(put)["callsite"] == list(h[:2])
            or not where["span"] == where["callsite"] == list(h[10:12]) == b.site(a)["span"] == b.site(a)["callsite"]
            or r["k"] != "Move" or not r["move_out"] or r["place"] != v["place"] or r["fields"] or v["fields"]
            or not r["repr"] == v["repr"] == w["repr"] or r["repr"]["glue"] or v["successor"] is not None
            or not r["type"] == v["type"] or not b.v[l]["ty"] == erased(w["type"]) == erased(r["type"])
            or not r["copy_type"] == b.v[l]["copy_type"] == b.v[q.local]["copy_type"]
            or not resolved_use(b, l, list(h[6:8]), True) or not path_to(b, a, put) or sole(b, a) != n
            or set(q.operands) != {0} or q.shape["arity"] != 1 or q.shape["variant"] != 1):
        return
    j = q.operands[0]
    e = b.events[j]
    k = e["place"]["local"]
    s = b.v[k]["source"]
    if (e["k"] != "Move" or not e["move_out"] or e["fields"] or e["place"]["projection"]
            or b.site(j) != b.site(a) or not b.scratch(k) or not b.v[k]["ref"] or s["macros"]
            or not s["span"] == s["callsite"] == q.members[0]
            or not e["copy_type"] == r["copy_type"] == b.v[k]["copy_type"] == b.v[k]["immutable_ref"]
            or b.v[k]["ty"] != erased(e["type"]) or b.v[l]["ty"] != "std::option::Option<" + b.v[k]["ty"] + ">"
            or only(p for p in b.users[k] if b.events[p]["k"] in READS | LEND) != j):
        return
    starts = list(b.defs[k])
    if not alternatives(b, k, j, starts):
        return
    if len(starts) == 1:
        if b.site(starts[0])["span"] != q.members[0]:
            return
    elif len(starts) == 2:
        arms = [r for r in b.d.hir["leg"] if r[4] == b.owner and list(r[7:9]) == q.members[0]]
        if (not sorted(r[-1] for r in arms) == ["else", "if"] or len({r[5] for r in arms}) != 1
                or any(only(r for r in arms if r[0] < b.site(i)["span"][0] < b.site(i)["span"][1] < r[1]) is None
                       for i in starts)
                or any(only(i for i in starts if r[0] < b.site(i)["span"][0] < b.site(i)["span"][1] < r[1]) is None
                       for r in arms)):
            return
    else:
        return
    return h, n, q, j, starts


def start(b, put, h, j, i):
    w, e = b.events[i], b.events[j]
    s = b.site(i)
    if (w["place"] != e["place"] or w["type"] != e["type"] or w["fields"] or w["unsize_slice"]
            or w["successor"] is not None or s["macros"] or s["span"] != s["callsite"]):
        return
    site = source(b, put, j, i, edit=h)
    if not site or site.activation is not None or not b.site(site.read) == b.site(site.start) == s:
        return
    r = b.events[site.read]
    l = r["place"]["local"]
    if not b.root(l) or b.v[l]["guard_ref"] or r["fields"]:
        return
    if site.what == "copy":
        if (r["place"]["projection"] or r["move_out"] or not b.v[l]["immutable_ref"]
                or not b.v[l]["copy_type"] or b.v[l]["ty"] != erased(w["type"])):
            return
        return site
    if site.what not in ("mutable", "immutable") or r["place"]["projection"] not in ([], ["deref"]):
        return
    if r["place"]["projection"] and not b.v[l]["ref"]:
        return
    loans = [(site.read, site.start)]
    if site.indirect:
        # Check the adjustment explicitly. The payload receipt does
        # not independently state the additional reborrow.
        borrow, slot = site.indirect
        adjust = b.events[borrow]
        if (slot != i or b.site(borrow) != s or adjust["fields"] or adjust["region"] == r["region"]
                or adjust["place"] != dict(r["store"], projection=["deref"])
                or not b.reaches(site.start, borrow)
                or erased(b.events[site.start]["type"]) != erased(w["type"])):
            return
        loans.append(site.indirect)
    for n, a in loans:
        issue = b.events[n]
        if (issue["k"] != "Borrow" or not same_loan(b, issue) or reference(b, n) != a
                or not path_to(b, n, j) or not live(b, n, j) or not live(b, n, put)):
            return
    return site


def lenders(b, site, cue):
    n = site.read
    p = b.events[n]["place"]
    l = p["local"]
    for t, name in anchors(b, l):
        m = t.m
        if (not anchored(b, m) or not dot(b, n, m) or not condition(b, n, m, cue)
                or m.symbols[0].partition("@")[0] != name):
            continue
        if site.what == "copy":
            src = copied(b, n, m)
            if src != name:
                continue
            hit = clause(t, cue, "[Tt]" + quote("his copies the immutable reference in " + name + "."),
                         "[Cc]" + quote("opy from " + name + "."))
        else:
            src = subject(b, n, m)
            if not src or src != ("*" if p["projection"] else "") + name:
                continue
            if any(k != n and b.events[k]["k"] in LEND and b.events[k]["place"] == p and dot(b, k, m)
                   and condition(b, k, m, cue) for k in b.users[l]):
                continue
            kind = site.what
            req = kind == "mutable" and mut_required(b, m, p)
            reason = f"requires mut on {name}"
            end = f" ({reason})" if req else ""
            brief = f", {reason}" if req else ""
            hit = clause(t, cue, "[Tt]" + quote(f"he {kind} borrow of {src} starts here{end}."),
                         quote(f"{src} borrowed ({kind}{brief})."))
        if hit:
            yield site.given + src, hit


def offers(b, put, data, site, t, name):
    h, n, q, j, starts = data
    goal = position(b, put, ((q.event, 0),), t.m)
    if goal != "the Some payload of " + name:
        return
    for cue in dict.fromkeys(cue for cue, _ in t.words[0]):
        if (cue == "On this path, " or not condition(b, site.read, t.m, cue)
                or len(starts) == 2 and (not cue or any(
                    condition(b, k, t.m, cue) for k in starts if k not in (site.start, *site.indirect)))):
            continue
        for noun, start_hit in lenders(b, site, cue):
            given = clause(t, cue, "[Tt]" + quote(goal[1:] + " receives " + noun + "."),
                           "[Ss]" + quote(f"tore {noun} in {goal}."))
            if given:
                yield [start_hit, given]


def receipts(b, put, data, sources):
    h, n, q, j, starts = data
    l = b.events[put]["place"]["local"]
    for t, name in anchors(b, l):
        m = t.m
        if (not anchored(b, m) or not dot(b, put, m) or m.symbols[0].partition("@")[0] != name
                or h[6:8] not in b.d.tokens[m.handle] or not only(u for u in b.d.hir["use"]
                    if u[4] == b.owner and u[:2] == h[6:8] and u[5:7] == (m.binding.start, m.binding.stop)
                    and u[-1] == m.binding.name)):
            continue
        found = [only(offers(b, put, data, site, t, name)) for site in sources]
        if all(found):
            hits = [hit for pair in found for hit in pair]
            if all(hits.count(hit) == 1 for hit in hits):
                yield hits


def selected_refs(b):
    for put in b.kind["Assignment"]:
        data = assignment(b, put)
        if not data:
            continue
        h, n, q, j, starts = data
        sources = [start(b, put, h, j, i) for i in starts]
        if not all(sources):
            continue
        hits = only(receipts(b, put, data, sources))
        if hits:
            keys = [j, q.event, n, put]
            via = []
            for site in sources:
                if site.what == "copy":
                    keys.append(site.read)
                else:
                    via.append(site.read)
                keys.append(site.start)
                via.extend(site.indirect)
            record(b, keys, hits, "selected reference received in the Some payload", via)
