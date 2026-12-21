"""A pattern borrows the named scrutinee or a part reached through it.

Check the use supplying this initializer, let test or match. The
arrow states the exact borrowed place and the binding dot identifies
the stored reference. In a single-variant pattern on &T the written
constructor can be the only source of the variant name.
"""
import re

from rv3_borrows import edge_matches, erased, formatting_macro, issue_store, issued, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import anchors, column, indefinite, on_site, qualifier, ref_kind, resolved_use
from rv3_inventory import region_points
from rv3_lending import end_phrases
from rv3_link_branch_ends import decision, names
from rv3_link_call_ends import continuous
from rv3_link_issuance import unique_path
from rv3_link_o_projections import binding
from rv3_link_payloads import agreement
from rv3_link_possible import distinct, origin
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row


def head(b, i):
    q = b.events[i]
    p, dst = q["place"], q["store"]
    l, k = p["local"], dst["local"]
    v, w = b.v[l], b.v[k]
    site = b.site(i)
    bb = b.blocks[q["at"][0]]
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or not b.root(l) or not b.root(k) or l == k
            or v["guard_ref"] or w["guard_ref"] or not w["user"] or not w["ref"]
            or dst["projection"] or b.rows[i]["lane"] != "normal" or only(b.peers(q["at"], LEND)) != i
            or not bb["real"] or bb["cleanup"] or b.site(a) != site or w["source"] != site
            or site["macros"] or site["lowering"] or site["span"] != site["callsite"]
            or not (pattern := w.get("pattern")) or pattern["macros"] or pattern["lowering"]
            or pattern["span"] != pattern["callsite"] or b.events[a]["auto_ref"]
            or b.events[a]["successor"] is not None or erased(b.events[a]["type"]) != w["ty"]
            or only(j for j in b.defs[k] if b.events[j]["place"] == dst) != a
            or not only(d for d in w["names"] if d["place"] == dst and d["source"] == site
                        and d["name"] == b.root(k))):
        return
    shared = w["immutable_ref"]
    x, z = site["span"]
    lo, hi = pattern["span"]
    if (q["kind"] != ("Shared" if shared else "Mut { kind: Default }") or w["copy_type"] != shared
            or not lo <= x < z <= hi or not w["ty"].startswith("&" if shared else "&mut ")):
        return
    if q["loan"] is None:
        if (not shared or not v["immutable_ref"] or p["projection"][:1] != ["deref"]
                or any(d["at"] == q["at"] for d in b.raw["loans"])):
            return
        region = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][q["loan"]]:
            return
        region = b.raw["indexed"]
    if tuple(q["at"]) not in region_points(region.get(str(q["region"]), "")):
        return
    via = []
    for case in outcomes(b, q["at"][0]):
        test = decision(b, *case[2:4])
        if not test or test[0] != case:
            return
        via.extend(test[1])
    return a, l, k, (lo, hi), via


def written(b, key, pat):
    """Only the expression supplying this exact pattern can resolve the lender."""
    lo, _ = pat
    spans = [h[:2] for h in b.d.hir["initializer"] if h[4] == b.owner and h[10:12] == pat]
    spans.extend(h[10:12] for h in b.d.hir["test"] if h[4] == b.owner and h[6:8] == pat)
    for (owner, token), leg in b.d.legs.items():
        if (owner != b.owner or leg[-1] != "match" or leg[8:10] != pat
                or not token.endswith(".0") or leg[4:8] not in b.d.hir["match"]):
            continue
        start, stop = leg[4], lo
        subject = re.fullmatch(rb"match\s+(\**\w+)\s*\{\s*", b.d.source[start:stop])
        if subject:
            spans.append((start + subject.start(1), start + subject.end(1)))
    span = only(spans)
    if not span:
        return
    x, y = span
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] == y
               and h[5:7] == (key.start, key.stop) and h[-1] == key.name)
    if (use and resolved_use(b, key.local, list(use[:2]), True)
            and b.d.source[x:use[0]] == b"*" * (use[0] - x)):
        return use, use[0] - x


def describe(b, i, key, pat, stars, label):
    q = b.events[i]
    v = b.v[key.local]
    k = q["store"]["local"]
    w = b.v[k]
    steps = q["place"]["projection"]
    shared = q["kind"] == "Shared"
    text = b.d.source[slice(*pat)].decode()
    target = b.root(k)
    ref = "ref " + ("" if shared else "mut ") + target
    item = b.source(i)
    ty = w["ty"][1 if shared else 5:]
    if not steps:
        if (not stars and not q["fields"] and text == item == ref and ty == v["ty"]
                and (shared or only(h for h in b.d.hir["editable"] if h[:2] == (key.start, key.stop)
                                    and h[-1]))):
            return label, None if shared else label, "whole"
        return
    if (steps[0] != "deref" or not v["ref"] or v["immutable_ref"] and not shared
            or not v["ty"].startswith("&" if v["immutable_ref"] else "&mut ")
            or v["immutable_ref"] and v["ty"].startswith("&mut ")):
        return
    inner = v["ty"][1 if v["immutable_ref"] else 5:]
    if steps == ["deref"]:
        if stars == 1 and not q["fields"] and item == text == ref and ty == inner:
            return "*" + label, None, "dereferenced"
        return
    if (steps == ["deref", {"downcast": 0}, {"field": 0}] and q["fields"] == ["0"]
            and (item == ref and stars == 1 or item == target and stars == 0)
            and not outcomes(b, q["at"][0]) and not any(
                b.events[j]["op"] == "Discriminant" and b.events[j]["input"] ==
                dict(local=key.local, projection=["deref"]) for j in b.kind["Assignment"])):
        variant = re.fullmatch(r"(\w+)::(\w+)\(" + re.escape(item) + r"\)", text)
        if variant and variant[1] in ("Self", inner.split("<")[0].split("::")[-1]):
            return f"the {variant[2]} part of *{label}", None, "variant"
    if (steps[:3] != ["deref"] * 3 or stars != 3 or len(steps) != 4 or item != ref
            or q["fields"] != [target] or not inner.startswith("std::boxed::Box<std::boxed::Box<")
            or not inner.endswith(">>")):
        return
    ty = inner[len("std::boxed::Box<std::boxed::Box<"):-2]
    pair = re.fullmatch(re.escape(ty) + r" \{ ref (?:mut )?(\w+), ref (?:mut )?(\w+) \}", text)
    if (pair and pair[1] != pair[2] and target in pair.groups() and isinstance(steps[3], dict)
            and set(steps[3]) == {"field"} and steps[3]["field"] >= 0):
        # Named fields can appear in either order in the pattern.
        # Use rustc's field name for this projected loan and require
        # a disjoint borrow of its sibling from the same pattern.
        other = next(name for name in pair.groups() if name != target)
        j = only(j for j in b.kind["Borrow"] if j != i and b.events[j]["place"]["local"] == key.local
                 and b.events[j]["fields"] == [other] and b.root(b.events[j]["store"]["local"]) == other
                 and b.v[b.events[j]["store"]["local"]].get("pattern") == w["pattern"])
        if j is None or not head(b, j):
            return
        sibling = b.events[j]
        if (sibling["loan"] is None or q["loan"] is None or sibling["loan"] == q["loan"]
                or sibling["place"]["projection"][:3] != steps[:3]
                or len(sibling["place"]["projection"]) != 4
                or sibling["place"]["projection"][3:] == steps[3:]):
            return
        return label + "." + target, None, "boxed field"


def receipts(b, i, a, l, k, pat):
    q, w = b.events[i], b.v[k]
    others = {j for j in b.users[l] if b.events[j]["k"] in LEND and b.events[j]["store"] != q["store"]}
    for t in b.overlays[1, k]:
        m = t.m
        if (m.role != "arrow" or t not in b.overlays[0, l] or m.lane or m.line != m.end
                or m.line != written_row(b, i) or not on_site(b, i, m)):
            continue
        start, stop = m.endpoints
        source, dest = (b.binding(m, h) for h in m.endpoints)
        left, right = column(b, l, m, 0), column(b, k, m, 1)
        key = binding(b, dest, k)
        x, y = b.site(i)["span"]
        if (not left or not right or (left, right) != tuple(x.partition("@")[0] for x in m.symbols)
                or not binding(b, source, l) or not key or not x <= dest.start < dest.stop == y
                or key[5] != ("ref" if w["immutable_ref"] else "mutref")
                or source not in b.d.declared[start] or dest not in b.d.declared[stop]
                or (dest.start, dest.stop) not in b.d.tokens[stop]
                or not (operand := written(b, source, pat)) or operand[0][:2] not in b.d.tokens[start]
                or not (part := describe(b, i, source, pat, operand[1], left))):
            continue
        place, need, kind = part
        noun = indefinite(w)
        reason = "requires mut on " + need if need else ""
        full = right + " receives " + noun + " to " + place + (" (" + reason + ")" if need else "") + "."
        short = place + " borrowed for " + right + " (" + ref_kind(w) + (", " + reason if need else "") + ")."
        if kind == "variant":
            short = "T" + short[1:]
        hit = t.match(quote(full), quote(short), context=qualifier(b, i))
        path = agreement(t, hit)
        if (path in (None, "On this path, ") or bool(outcomes(b, q["at"][0])) != bool(path)
                or not unique_path(b, i, m, path, distinguished=others)):
            continue
        for dot, name in anchors(b, k):
            d = dot.m
            if (d.lane or name != right or d.handle != stop or d.binding != dest or d.line != m.line
                    or d.endpoints != (stop, None) or d.line != d.end or not on_site(b, a, d)
                    or not unique_path(b, i, d, path, distinguished=others)):
                continue
            got = dot.match(quote(f"{right} now holds {noun}."), quote(f"{right} gets {noun}."),
                            context=qualifier(b, a))
            if agreement(dot, got) == path:
                yield [hit, got], source, place, right, kind


def last_operation(b, n, a, k, dest):
    """The named binding feeds formatting, or the end is on a write through it."""
    e = b.events[n]
    if mac := macro_call(b, n):
        c = call(b, n)
        if (not c or mac[1] != "println" or c.block["callee"] != "std::io::_print"
                or c.block["end"] != e["at"] or b.events[c.result]["successor"] != e["successor"]):
            return
        read = only(j for j in b.users[k] if b.events[j]["k"] == "Borrow"
                    and formatting_macro(b, j) == mac and not b.events[j]["place"]["projection"])
        if (read is not None and b.reaches(a, read) and b.events[read]["kind"] == "Shared"
                and (put := issue_store(b, read)) is not None and issued(b, put) == read):
            return [read, put, c.result]
        return
    x, z = b.site(n)["span"]
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x <= h[0] < h[1] <= z
               and h[5:7] == (dest.start, dest.stop) and h[-1] == dest.name)
    write = only(b.peers(e["at"], "Assignment", dict(local=k, projection=["deref"])))
    if (use and resolved_use(b, k, list(use[:2]), True) and write is not None and b.reaches(a, write)
            and b.site(n) == b.site(write) and b.site(n)["span"] == b.site(n)["callsite"]):
        return [write]


def finish(b, i, a, l, k, source, place, name, hits):
    q = b.events[i]
    if q["loan"] is None or q["kind"] == "Shared":
        return
    n = only(j for j in b.kind["LoanEnd"] if edge_matches(b, i, j) and not b.rows[j]["rule"])
    if n is None or b.reasons[n] or origin(b, i, n) != [i, a] or not continuous(b, i, n):
        return
    e = b.events[n]
    dest = b.by_target[hits[1][0]].m.binding
    tag = " created for " + name
    if (tag not in names(b, i, n) or edges(b, e["at"]) != [tuple(e["successor"])]
            or b.rows[n]["lane"] != "normal" or e["imaginary"] or outcomes(b, e["at"][0])
            or not (steps := last_operation(b, n, a, k, dest))):
        return
    tail = only(end_phrases(b, n))
    if not tail:
        return
    stem = "The mutable borrow of " + place + tag + " ends"
    claims = []
    for t, _ in anchors(b, l):
        m = t.m
        if (m.binding != source or m.lane or m.handle != b.by_target[hits[0][0]].m.endpoints[0]
                or m.endpoints != (m.handle, None) or m.line != m.end or m.line != written_row(b, n)
                or not on_site(b, n, m) or not check_path(b, n, m, "") or not distinct(b, i, n, m, "", tag)):
            continue
        claim = t.match(quote(stem + " " + tail[0] + "."), quote(stem + tail[1] + "."), context=qualifier(b, n))
        if agreement(t, claim) == "":
            claims.append(claim)
    if hit := only(claims):
        b.record([n], [*hits, hit], "reference pattern loan ends at its named use", via=[i, a, *steps])


def run(b):
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (proof := head(b, i)):
            continue
        a, l, k, pat, via = proof
        if found := only(receipts(b, i, a, l, k, pat)):
            hits, source, place, name, kind = found
            b.record([i], hits, "reference pattern on " + kind + " scrutinee", via=[a, *via])
            if kind == "variant":
                finish(b, i, a, l, k, source, place, name, hits)
