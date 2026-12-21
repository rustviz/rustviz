"""The input itself has an occurrence before any conditional Drop."""
from rv3_contact import on_site, qualifier
from rv3_cut_inputs import address, end, maker_of, ref
from rv3_cut_text import link, phrase
from rv3_observe import only
from rv3_paths import written_row


def following_drops(b, v, t):
    """Only accept the complete dot when both drops follow the loan.
    Read the exact ? taking the call's result and match each outcome
    to its own destruction of this temporary.
    """
    from rv3_destruction import path_context, single_runtime
    from rv3_link_patterns import path_to
    from rv3_link_try import alternatives, operator
    from rv3_paths import outcomes
    if not v or not all(len(seq) == 3 for seq in t.words):
        return
    # The next call may be preceded by StorageDead of an argument.
    c = only(k for k in b.kind["CallResult"] if b.events[k]["at"][0] == b.events[v.end]["successor"][0])
    op = None if c is None else operator(b, c)
    if not op or op[2] != v.final:
        return
    alts = alternatives(b, op[0])
    if not alts:
        return
    yes, no, test = alts
    select = b.blocks[b.events[test[0]]["at"][0]]
    if not select["checked"] or select["checked_targets"] != select["targets"]:
        return
    drops = [j for j in b.kind["DropSite"] if b.events[j]["place"] == b.events[v.issue]["place"]]
    if len(drops) != 2 or not b.reaches(v.end, c):
        return
    via = [c, op[1], *test]
    for z, (arm, cue, branch) in enumerate((("Break", "When ? takes the early exit, ", no),
                                           ("Continue", "When ? succeeds, ", yes)), 1):
        site = only(j for j in drops if any(a[:2] == ("variant", arm) and a[4] == test[1]
                                            for a in outcomes(b, b.events[j]["at"][0])))
        if site is None or not path_to(b, branch[0], site) or not b.reaches(v.end, site):
            return
        death = b.events[site]
        block = b.blocks[death["at"][0]]
        if (not block["checked"] or not block["real"] or block["cleanup"]
                or block["checked_targets"] != block["targets"] or block["end"] != death["at"]
                or not death["drop_live"] or death["normal"] not in block["targets"]
                or not death["arrivals"] or any(a["absent"] or not a["whole"] for a in death["arrivals"])):
            return
        run = single_runtime(b, site)
        path = path_context(b, site, t)
        if (run is None or not path or path[0] != "this temporary"
                or t.words[0][z] != (cue, "Rust drops this temporary here.")
                or t.words[1][z] != (cue, "this temporary dropped.")
                or any(not path[1](t.m, seq, z, 1) for seq in t.words)):
            return
        via.extend([*branch, site, run])
    return tuple(via)


def early(b, i, v):
    j = maker_of(b, i)
    if j is None or (b.events[j].get("aggregate") or {}).get("kind") != "struct":
        return
    l = b.events[i]["place"]["local"]
    n, a = end(b, i), ref(b, i)
    if n is None or a is None or b.events[i]["kind"] != "Shared":
        return
    h, p = b.events[j]["at"]
    m = b.events[n]
    if (b.events[i]["at"] != [h, p+1] or b.site(j)["macros"] or b.site(i)["macros"]
            or not b.scratch(l) or not b.v[l]["needs_drop"]):
        return
    if v:
        if (v.style != "receiver" or v.how != "immutably" or v.slot != 1 or v.count != 1
                or b.site(j) != b.site(i) or v.ids != (i, n)):
            return
        base = f"{v.name} borrows this temporary immutably"
        long, short, via = base + " until the call returns.", base + " for the call.", v.via
    else:
        span = address(b, i, j)
        if (not b.events[a].get("ignored_let") or not span or m["at"] != [h, p+2]
                or m["successor"] != [h, p+3] or b.site(n) != b.site(i)
                or b.users[b.events[i]["store"]["local"]]
                or not only(r for r in b.d.hir["initializer"] if r[4] == b.owner
                            and list(r[:2]) == span and b.d.source[r[10]:r[11]] == b"_"
                            and r[6:14] in b.d.hir["let"])):
            return
        long = "Rust borrows this temporary immutably until let _ discards the reference."
        short, via = "The immutable borrow of this temporary ends at let _.", (j, a)
    candidates = []
    for t in b.lines[written_row(b, n)]:
        m = t.m
        if (not m.hit or m.role != "dot" or m.line != m.end or m.lane
                or m.endpoints != (m.handle, None) or not link(b, m.handle, l)
                or m.binding != b.d.temp_bindings[m.handle] or m.column != b.d.columns[m.handle]
                or any(not on_site(b, k, m) or not qualifier(b, k)(m, seq, 0, 1)
                       for seq in t.words for k in (i, n, *via))):
            continue
        tail = () if all(len(seq) == 1 for seq in t.words) else following_drops(b, v, t)
        if tail is None:
            continue
        hit = phrase(t, [long], [short], whole=not tail)
        if hit and hit[1][0] == hit[2][0] == 0:
            candidates.append((hit, tail))
    answer = only(candidates)
    if answer:
        hit, tail = answer
        return (i, n), [hit], (*via, *tail)
