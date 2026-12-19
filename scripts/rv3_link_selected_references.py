"""A selected Option field supplies a named reference in an or-pattern.

The binding has two possible writers. Match the path of each arrow to
its own receipt clause and the exact Ref instruction. A guard's own
if-let is a separate test from the pattern of the enclosing match arm.
"""
from rv3_borrows import issued
from rv3_contact import on_site
from rv3_link_o_choiceparts import read
from rv3_observe import only
from rv3_paths import check_path


def alternatives(b, local):
    v = b.v[local]
    defs = b.defs[local]
    if len(defs) != 2 or not v["user"] or not v["ref"] or not v.get("pattern"):
        return
    area = tuple(v["pattern"]["span"])
    parts = sorted(p for p in b.d.hir["or_part"] if p[0] == b.owner and p[4:6] == area)
    if (len(parts) != 2 or parts[0][:2] != parts[1][:2]
            or [p[2:4] for p in parts] != [(0, 2), (1, 2)]
            or (parts[0][8], parts[1][9]) != area or parts[0][9] >= parts[1][8]
            or b.d.source[parts[0][9]:parts[1][8]].strip() != b"|"
            or any(g[4] == b.owner and g[7:9] == area for g in b.d.hir["guard"])):
        return
    # Written order is independent of both MIR and tooltip order.
    stores = sorted(defs, key=lambda n: b.site(n)["span"])
    loans = []
    tokens = set()
    for n, part in zip(stores, parts, strict=True):
        e = b.events[n]
        a, z = b.site(n)["span"]
        if (e["k"] != "Assignment" or e["op"] != "Ref" or e["fields"]
                or e["place"] != dict(local=local, projection=[])
                or only(b.peers(e["at"], "Assignment")) != n
                or not part[8] <= a < z <= part[9]):
            return
        i = issued(b, n)
        if i is None or b.events[i]["store"] != e["place"] or b.events[i]["fields"] != [str(part[2]), "0"]:
            return
        name = only(h for h in b.d.hir["binding"] if a < h[0] < h[1] == z and h[4] == b.root(local))
        if not name or b.d.source[slice(*name[:2])].decode() != name[4]:
            return
        tokens.add(name[:2])
        loans.append(i)
    # Reuse the complete two-field loan proof, including discriminants,
    # opposite branch, source and holder definitions, and both styles.
    proof = read(b, *loans)
    if not proof:
        return
    rows, support = proof
    claims = []
    for n, (i, arrow, hold, end, _) in zip(stores, rows, strict=True):
        if n not in support or issued(b, n) != i:
            return
        receipt = b.by_target[hold[0]]
        if not tokens <= b.d.tokens[receipt.m.handle]:
            return
        for hit in (arrow, hold):
            t = b.by_target[hit[0]]
            if not on_site(b, n, t.m):
                return
            for words, (pos, width) in zip(t.words, hit[1:], strict=True):
                if width != 1 or not check_path(b, n, t.m, words[pos][0]):
                    return
        claims.append((n, [arrow, hold], [*loans, *support, end]))
    return claims


def selected_references(b):
    if not any(p[0] == b.owner for p in b.d.hir["or_part"]):
        return
    for local in list(b.defs):
        for n, hits, via in alternatives(b, local) or ():
            if not b.rows[n]["rule"] and not b.reasons[n]:
                b.record([n], hits, "store the selected field reference in the shared pattern binding",
                         via=[k for k in dict.fromkeys(via) if k != n])
