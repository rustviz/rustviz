"""Reassign a reference after both arms supply a value.

The resulting reference is named at the receiving dot. Require the
lender or copy on each arm and that arm's own receipt, including the
case where the old reference supplies the new one.
"""
from rv3_borrows import erased
from rv3_contact import anchors, resolved_use
from rv3_link_destructure import alternatives
from rv3_link_prepared_refs import anchored
from rv3_link_selected_refs import lenders, start
from rv3_link_updates import dot
from rv3_observe import READS, LEND, only
from rv3_paths import check_path, direct_outcome, outcomes
from rv3_transfers import using
from rv3_writes import written


def join(b, i):
    e = b.events[i]
    k = e["place"]["local"]
    if (not b.v[k]["ref"] or e["place"]["projection"] or e["fields"] or e["auto_ref"] or e["unsize_slice"]
            or e["successor"] is not None or not b.root(k) or b.v[k]["guard_ref"]):
        return
    n = using(b, i)
    if n is None:
        return
    r = b.events[n]
    p = r["place"]
    l = p["local"]
    if (r["k"] != "Move" or not r["move_out"] or p["projection"] or r["fields"] or not b.scratch(l)
            or not b.v[l]["ref"] or r["repr"] != e["repr"] or r["repr"]["glue"]
            or not b.v[l]["ty"] == erased(r["type"]) == erased(e["type"]) == b.v[k]["ty"]
            or not b.v[l]["immutable_ref"] == b.v[k]["immutable_ref"] == r["copy_type"]
            == b.v[l]["copy_type"] == b.v[k]["copy_type"]
            or only(j for j in b.users[l] if b.events[j]["k"] in READS | LEND) != n):
        return
    h = written(b, i)
    s, o = b.site(i), b.v[l]["source"]
    if (not h or h[-1] != "assign" or h[2] != h[3] or h[6] != h[0] or h[11] != h[1]
            or s["macros"] or o["macros"] or s["lowering"] or b.site(n) != s
            or not s["span"] == s["callsite"] == list(h[:2]) or not o["span"] == o["callsite"] == list(h[10:12])
            or not resolved_use(b, k, list(h[6:8]), True) or outcomes(b, e["at"][0])
            or only(j for j in b.defs[k] if b.site(j)["span"] == s["span"]) != i):
        return
    arms = sorted([q for q in b.d.hir["leg"] if q[4] == b.owner and q[7:9] == h[10:12]], key=lambda q: q[6])
    defs = sorted(b.defs[l], key=lambda j: b.site(j)["span"])
    if (len(defs) != 2 or not alternatives(b, l, n, defs)
            or [(q[6], q[-1]) for q in arms] != [(0, "if"), (1, "else")]
            or arms[0][5] != arms[1][5] or arms[0][11:13] != arms[1][11:13]):
        return
    heads, sources = set(), []
    for arm, j in zip(arms, defs, strict=True):
        a, z = b.site(j)["span"]
        case = only(outcomes(b, b.events[j]["at"][0]))
        if not arm[0] < a < z < arm[1] or not case or case[:2] != ("bool", arm[6] == 0):
            return
        _, _, branch, entry, _ = case
        bb = b.blocks[branch]
        if (not bb["checked"] or bb["targets"] != bb["checked_targets"] or entry != b.events[j]["at"][0]
                or case != direct_outcome(b, branch, entry) or b.pred.get((entry, 0)) != {tuple(bb["end"])}):
            return
        test = bb["tested"]
        x = only(b.defs[test["local"]])
        if (x is None or test["projection"] or not b.scratch(test["local"]) or b.events[x]["place"] != test
                or b.events[x]["type"] != "bool" or b.site(x)["macros"]
                or not b.site(x)["span"] == b.site(x)["callsite"] == list(arm[11:13])):
            return
        site = start(b, i, h, n, j)
        if (not site or b.events[site.read]["at"][0] != entry
                or site.what == "mutable" and r["copy_type"] or site.what != "mutable" and not r["copy_type"]):
            return
        heads.add((branch, x))
        sources.append(site)
    if len(heads) == 1:
        return h, n, only(heads)[1], sources


def sentence(t, cue, ex, br):
    spans = [only(k for k, pair in enumerate(words) if pair == (cue, expected))
             for words, expected in zip(t.words, (ex, br), strict=True)]
    if spans[0] is not None and spans[0] == spans[1]:
        return t.target, [spans[0], 1], [spans[1], 1]


def receipts(b, i, h, sources):
    k = b.events[i]["place"]["local"]
    kind = "an immutable" if b.v[k]["immutable_ref"] else "a mutable"
    for t, name in anchors(b, k):
        m = t.m
        if (not dot(b, i, m) or not anchored(b, m) or m.lane or m.symbols[1]
                or m.symbols[0].partition("@")[0] != name or not check_path(b, i, m, "")
                or h[6:8] not in b.d.tokens[m.handle] or not only(u for u in b.d.hir["use"]
                    if u[4] == b.owner and u[:2] == h[6:8] and u[5:7] == (m.binding.start, m.binding.stop)
                    and u[-1] == m.binding.name)):
            continue
        headline = sentence(t, "", f"{name} now holds {kind} reference.", f"{name} gets {kind} reference.")
        if not headline:
            continue
        pos = headline[1][0]
        hits = [headline]
        for offset, site in enumerate(sources, 1):
            if pos+offset >= len(t.words[0]):
                break
            cue = t.words[0][pos+offset][0]
            if (not cue or cue == "On this path, " or not check_path(b, site.read, m, cue)
                    or not check_path(b, site.start, m, cue)
                    or any(check_path(b, other.read, m, cue) for other in sources if other != site)):
                break
            proof = only(lenders(b, site, cue))
            if not proof:
                break
            noun, lender = proof
            hit = sentence(t, cue, f"{name} receives {noun}.", f"store {noun} in {name}.")
            if not hit or hit[1][0] != pos+offset:
                break
            hits.extend((lender, hit))
        else:
            if all(hits.count(hit) == 1 for hit in hits):
                yield hits


def ref_choices(b):
    for i in b.kind["Assignment"]:
        data = join(b, i)
        if not data:
            continue
        h, n, test, sources = data
        hits = only(receipts(b, i, h, sources))
        if not hits or any(b.rows[j]["rule"] or b.reasons[j] for j in (i, n)):
            continue
        # Keep the joined instruction separate from each arm. The
        # visible reference does not identify a second adjustment.
        via = [test]
        for site in sources:
            via.extend([site.read, site.start, *site.indirect])
        b.record([i, n], hits, "receive the reference selected by the if expression", via=via)
        for site in sources:
            j = site.start
            if not site.indirect and not b.rows[j]["rule"] and not b.reasons[j]:
                b.record([j], hits, "supply the reference on this arm",
                         via=[n, i, *(v for v in via if v != j)])
