"""Conversion of an explicit reference to a slice or trait object reference.

Require the actual Unsize cast, the two Ref instructions and the
received value at a distinct binding. The named input is borrowed.
Only an unnamed reference is consumed by the conversion.
"""
import re

from rv3_arguments import sole
from rv3_borrows import issued, mut_required
from rv3_contact import column, on_site
from rv3_link_deref import includes
from rv3_link_index_receivers import same_loan
from rv3_link_initializers import destination
from rv3_link_issuance import reference, subject
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import READS, only, quote
from rv3_paths import outcomes
from rv3_trait_objects import plain
from rv3_transfers import using


def conversion(b, i):
    w = b.events[i]
    if (w["op"] != "Cast" or not w.get("unsize_ref") or w["place"]["projection"] or w["fields"]
            or w["successor"] or w["auto_ref"] or w["constant"] or w["aggregate"] or w["ignored_let"]
            or w["repr"]["glue"] or w["repr"]["plain"] or b.site(i)["macros"] or b.site(i)["lowering"]
            or b.site(i)["span"] != b.site(i)["callsite"] or outcomes(b, w["at"][0])):
        return
    n = only(b.peers(w["at"], READS))
    if n is None:
        return
    u = b.events[n]
    j = b.definition(n)
    if (j is None or u["k"] != "Move" or not u["move_out"] or u["op"] != "Cast" or u["ordinal"]
            or u["fields"] or u["place"] != b.events[j]["place"] or u["repr"] != w["repr"]
            or u["type"] != b.events[j]["type"] or sole(b, j) != n or not path_to(b, j, n)
            or b.site(n) != b.site(i)):
        return
    shared = u["copy_type"]
    prefix = "&" if shared else "&mut "
    a, z = plain(u["type"]), plain(w["type"])
    if not a.startswith(prefix) or not z.startswith(prefix) or a == z:
        return
    before, after = a[len(prefix):], z[len(prefix):]
    if after.startswith("dyn ") and "dyn " not in before and not w["unsize_slice"]:
        noun = "trait object reference"
    elif ((array := re.fullmatch(r"\[(.+); [0-9]+\]", before))
          and after == "[" + array[1] + "]" and w["unsize_slice"] == (not shared)):
        noun = "slice"
    else:
        return
    return j, n, shared, before, z, noun


def addressed(b, i, j, shared, before):
    r = issued(b, j)
    if r is None:
        return
    adj = b.events[r]
    a = only(b.defs[adj["place"]["local"]])
    q = issued(b, a) if a is not None else None
    if q is None:
        return
    e = b.events[q]
    source = e["place"]["local"]
    name = b.root(source)
    v = b.v[source]
    site = b.site(q)
    start, stop = site["span"]
    base = only(d for d in b.defs[source] if b.events[d]["place"] == e["place"])
    if (not name or not v["user"] or v["guard_ref"] or v["ty"] != before or e["place"]["projection"]
            or e["fields"] or base is None or not b.reaches(base, q) or e["loan"] is None
            or e["kind"] != ("Shared" if shared else "Mut { kind: Default }")
            or adj["place"] != dict(local=e["store"]["local"], projection=["deref"]) or adj["fields"]
            or adj["kind"] != e["kind"] or adj["loan"] == e["loan"] or adj["region"] == e["region"]
            or sole(b, a) != r or not path_to(b, a, r) or not includes(b, q, r)
            or not all(b.rows[k]["rule"] == "C8" for k in (r, j))
            or b.source(q) != ("&" if shared else "&mut ") + name
            or site["callsite"] != site["span"] or site["macros"] or site["lowering"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (start, stop))
            or b.site(i)["span"][0] != start or stop > b.site(i)["span"][1]):
        return
    bb, pos = e["at"]
    if adj["at"] != [bb, pos + 1] or b.events[i]["at"] != [bb, pos + 2]:
        return
    for loan, store in ((q, a), (r, j)):
        x = b.events[store]
        if (not same_loan(b, b.events[loan]) or reference(b, loan) != store or not includes(b, loan, i)
                or b.site(loan) != site or b.site(store) != site or not x["auto_ref"]
                or x["repr"] != b.events[i]["repr"] or plain(x["type"]) != plain(b.events[j]["type"])):
            return
    return base, q, a, r


def delivered(b, i, ty, shared):
    p = b.events[i]["place"]
    ids = []
    cast = b.v[p["local"]]
    if (cast["ty"] != ty or not cast["ref"] or cast["immutable_ref"] != shared
            or cast["copy_type"] != shared or cast["needs_drop"]):
        return
    w = i
    if b.scratch(p["local"]):
        n = sole(b, i, READS)
        if n is None or b.definition(n) != i or not path_to(b, i, n):
            return
        e = b.events[n]
        w = only(b.peers(e["at"], "Assignment"))
        if (w is None or using(b, w) != n or e["k"] != ("Copy" if shared else "Move")
                or e["copy_type"] != shared or bool(e["move_out"]) == shared or e["fields"]
                or e["place"] != p or e["ordinal"] or e["type"] != b.events[i]["type"]
                or cast["source"] != b.site(i) or b.site(n) != b.site(i) or b.site(w) != b.site(i)
                or b.events[w]["at"][0] != b.events[i]["at"][0] or b.events[w]["successor"]
                or b.events[w]["repr"] != e["repr"] or e["repr"] != b.events[i]["repr"]):
            return
        ids = [n, w]
    put = b.events[w]
    k = put["place"]["local"]
    v = b.v[k]
    pat = v.get("pattern")
    if (not b.root(k) or not v["user"] or not pat or pat != v["source"] or pat["macros"]
            or pat["span"] != pat["callsite"] or put["place"]["projection"] or put["fields"]
            or v["ty"] != ty or not v["ref"] or v["guard_ref"] or plain(put["type"]) != ty
            or v["copy_type"] != shared or v["immutable_ref"] != shared or v["needs_drop"]
            or only(h for h in b.defs[k] if b.events[h]["place"] == put["place"]) != w):
        return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == tuple(pat["span"])
                and h[:2] == tuple(b.site(i)["span"]) and h[6] <= h[10] < h[11] < h[0] < h[1] < h[7])
    if init:
        return w, k, init, ids


def lender(b, q, t, src, shared, full, brief):
    # A last-use qualifier can share the lender's dot. Keep the
    # complete and correctly ordered wording in both styles.
    e = b.events[q]
    p = e["place"]
    last = list(b.peers(e["at"], "ReferenceLastUse", p))
    a, z = [full], [brief]
    if last:
        n = only(last)
        if n is None or not b.v[p["local"]]["ref"] or b.events[n]["also_defines"]:
            return
        if shared:
            a.insert(0, f"This is the last direct use of the reference in {src}.")
            z.insert(0, f"Last direct use of {src}.")
        else:
            a.extend([f"This is the last direct use of {src}.", "Indirect uses count separately."])
            z.extend([f"Last direct use of {src}.", "Indirect uses count separately."])
    if all(len(seq) == len(a) and not any(h for h, _ in seq) for seq in t.words):
        return t.match(list(map(quote, a)), list(map(quote, z))), last


def visible(b, q, i, w, k, init, shared, noun):
    src = b.root(b.events[q]["place"]["local"])
    dst = b.root(k)
    kind, art = ("immutable", "an immutable") if shared else ("mutable", "a mutable")
    for t in b.lines[b.site(q)["line"]]:
        m = t.m
        if (m.lane or not dot(b, q, m) or not anchored(b, m) or subject(b, q, m) != src
                or m.symbols != (src, "") or (not shared and not mut_required(b, m, b.events[q]["place"]))):
            continue
        full = f"The {kind} borrow of {src} starts here" + ("" if shared else f" (requires mut on {src})") + "."
        brief = src + " borrowed (" + kind + ("" if shared else ", requires mut on " + src) + ")."
        origin = lender(b, q, t, src, shared, full, brief)
        if not origin or not origin[0]:
            continue
        first, last = origin
        for u in b.participants[k]:
            g = u.m
            if (g.lane or not dot(b, w, g) or not anchored(b, g) or not on_site(b, i, g)
                    or not destination(b, k, u, init) or g.symbols != (dst, "") or column(b, k, g) != dst
                    or not only(h for h in b.d.hir["binding"] if h[:2] == init[10:12]
                                and h[4:] == (dst, "ref" if shared else "mutref"))
                    or any(len(seq) != 2 or any(h for h, _ in seq) for seq in u.words)):
                continue
            text = f"{art} reference to {src} to {art} {noun} for {dst}."
            end = u.match([quote(f"{dst} now holds {art} reference."), quote("This converts " + text)],
                          [quote(f"{dst} gets {art} reference."), quote("Convert " + text)])
            if not end:
                continue
            for v in b.lines[g.line]:
                p = v.m
                if (p.role == "arrow" and not p.lane and p.line == p.end and p.symbols == (src, dst)
                        and p.endpoints == (m.handle, g.handle) and on_site(b, q, p) and on_site(b, w, p)
                        and all(len(seq) == 1 and not seq[0][0] for seq in v.words)
                        and (arrow := v.match(quote(full), quote(brief)))):
                    yield [first, arrow, end], last


def proofs(b):
    if b.body != b.owner or b.raw["kind"] != "Fn":
        return
    for i in b.kind["Assignment"]:
        if not (data := conversion(b, i)):
            continue
        j, n, shared, before, ty, noun = data
        start = addressed(b, i, j, shared, before)
        end = delivered(b, i, ty, shared)
        if not start or not end:
            continue
        base, q, a, r = start
        w, k, init, tail = end
        if ((w == i) != (b.site(q) == b.site(i))
                or not includes(b, q, w) or not includes(b, r, w)):
            continue
        proof = only(visible(b, q, i, w, k, init, shared, noun))
        if not proof:
            continue
        hits, last = proof
        # Distinguish the explicit Copy out of a converted shared
        # reference. The receipt names the conversion but no copy.
        via = [base, q, a, r, j, *last]
        if shared and tail:
            via.append(tail[0])
            tail = tail[1:]
        yield [n, i, *tail], hits, via, w


def unsized_references(b):
    for ids, hits, via, _ in proofs(b):
        if not any(b.rows[j]["rule"] or b.reasons[j] for j in ids):
            b.record(ids, hits, "reference converted to slice or trait object at binding", via=via)
