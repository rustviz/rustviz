"""A call supplies a reassignment at a verified replacement edge.

Several calls can have the same name, the same line and even the same
pair of arrow endpoints. For such a series require the independent
ordering of the replacement edges, and the exact ordinal on the dot.
"""
from rv3_borrows import mut_required
from rv3_contact import anchors, column, on_site, resolved_use
from rv3_link_branch_products import condition, record
from rv3_link_call_refs import assignment
from rv3_link_call_writes import assigned, old_value, phrase
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_prepared_refs import anchored
from rv3_link_result_fields import direct
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import written_row
from rv3_transfers import noncopy, using
from rv3_writes import written


def source(b, i):
    try:
        from rv3_overwrites import same_place
    except ModuleNotFoundError as error:
        if error.name != "rv3_overwrites":
            raise
        return
    w = b.events[i]
    p = w["place"]
    l = p["local"]
    v = b.v[l]
    if (p["projection"] or not b.root(l) or v["copy_type"] or v["ref"] or not v["needs_drop"]
            or w["fields"] or w["unsize_slice"] or w["successor"] is not None):
        return
    j = using(b, i)
    if j is None or not noncopy(b.events[j]):
        return
    c = assigned(b, i, j)
    if not c:
        return
    r = b.events[j]
    u = b.events[c.result]
    d = only(d for d in b.kind["DropSite"] if b.events[d]["place"] == p
             and b.events[d]["normal"] == w["at"])
    if (d is None or not w["repr"]["glue"] or not w["repr"] == r["repr"] == u["repr"]
            or r["fields"] or u["fields"] or r["place"] != u["place"] or not u["successor"]
            or not b.v[r["place"]["local"]]["needs_drop"]
            or not w["type"] == r["type"] == u["type"] or not b.reaches(c.result, d)
            or not path_to(b, c.result, d) or not path_to(b, d, i) or b.site(d) != b.site(i)
            or not resolved_use(b, l, b.site(i)["span"], True)
            or written(b, i)[6:8] != tuple(b.site(i)["span"])):
        return
    e = b.events[d]
    if e["tracked"] and e["glue"] and e["arrivals"] and same_place(b, d) == i:
        return j, c, d


def numbered(b, i, c, d, t, name):
    from rv3_overwrites import ord_name, sequence, series, step

    m = t.m
    slots = series(b, m)
    if (not slots or m.lane or (d, i, name) not in slots
            or not all(sequence(b, m, text) for text in m.words)):
        return
    prior = old_value(b, c, i)
    if not prior or prior[0] != d:
        return
    rank = slots.index((d, i, name))
    ordinal = ord_name(rank)
    fn = c.target()
    src = b.events[i]["type"]
    if src == "std::string::String":
        if not mut_required(b, m, b.events[i]["place"]):
            return
        full = f"{name} owns the replacement String moved from {fn}’s result (requires mut on {name})."
        brief = f"{name} gets the replacement String from {fn} (moved, requires mut on {name})."
    else:
        full = f"{name} holds a value moved from {fn}’s result."
        brief = f"{name} gets a value from {fn} (moved)."

    def timing(mark, seq, start, width):
        head = seq[start][0]
        after = seq[start + 1][0]
        return (head == f"Before the {ordinal} reassignment, " and after == f"After the {ordinal} reassignment, "
                and step(b, d, mark, head) and step(b, i, mark, after))

    hit = t.match([quote(f"Rust drops the old value in {name}."), quote(full)],
                  [quote(f"old value in {name} dropped."), quote(brief)], context=timing)
    if hit:
        yield [hit], list(prior), "result supplied at the numbered reassignment"


def previous(b, i, d):
    e = b.events[d]
    p = e["place"]
    if (e["drop_live"] or p not in e["absent"] or p in e["initialized"]
            or any(not a["absent"] or a["any"] or a["root"] or a["parts"] for a in e["arrivals"])
            or any(True for _ in b.peers(e["at"], "RuntimeDrop"))
            or any(a["at"] == e["at"] and not a["cleanup"] and a["op"] in ("box", "drop")
                   for a in b.raw["runtime_graph"])):
        return
    return only(j for j in b.users[p["local"]] if b.events[j]["place"] == p and noncopy(b.events[j])
                and b.events[j]["type"] == b.events[i]["type"] and b.reaches(j, d) and path_to(b, j, d))


def arrows(b, c, l, m, name):
    fn = c.target()
    for a in b.overlays[1, l]:
        ar = a.m
        if (ar.role != "arrow" or ar.endpoints != (None, m.handle) or ar.symbols != (fn, m.symbols[0])
                or ar.lane or not ar.line == ar.end == m.line or not direct(b, c, ar)
                or column(b, l, ar, 1) != name or b.binding(ar, m.handle) != m.binding):
            continue
        yield a


def restored(b, i, c, d, t, name):
    prior = previous(b, i, d)
    if prior is None or b.events[i]["type"] != "std::string::String":
        return
    l = b.events[i]["place"]["local"]
    m = t.m
    fn = c.target()
    for a in arrows(b, c, l, m, name):
        ar = a.m
        move = phrase(b, a, c.result,
                      "[Tt]" + quote(f"he String returned by {fn} moves to {name}, reinitializing it."),
                      quote(f"{name} is initialized again with a move from {fn}’s result."))
        cue = agreement(a, move)
        if (cue is None or m.lane and not cue or not condition(b, i, ar, cue)
                or not condition(b, c.result, m, cue) or not condition(b, d, m, cue)):
            continue
        for suffix in ("", " (requires mut on " + name + ")"):
            if suffix and not mut_required(b, m, b.events[i]["place"]):
                continue
            hit = phrase(b, t, i, [quote(f"{name} owns a String from {fn} again after the move{suffix}."),
                                   quote(f"This write runs no destructor for {name}.")],
                         [quote(f"{name} gets a new String from {fn}{suffix}."), quote(f"No destructor for {name}.")])
            if agreement(t, hit) == cue:
                yield [move, hit], [prior, d], "result replaces a moved whole String without a drop"


def guarded(b, i, c, d, t, name):
    """The replacement executes inside the guard, before entering the arm."""
    m = t.m
    x, y = written(b, i)[:2]
    g = only(h for h in b.d.hir["guard"] if h[4] == b.owner and h[0] <= x < y <= h[1])
    leg = b.d.legs.get((b.owner, m.lane))
    p = b.events[i]["place"]
    prior = old_value(b, c, i)
    if (not g or not leg or leg[-1] != "match" or leg[8:12] != g[7:11]
            or m.lane != f"{g[5]}.{g[6]}" or g[1] > leg[0] or not g[2] == m.line == g[3]
            or m.line != written_row(b, i) or m.line != written_row(b, c.result)
            or not prior or prior[0] != d or b.events[i]["type"] != "std::string::String"
            or not mut_required(b, m, p)
            or not any(s.hit and s.handle == m.handle and s.lane == m.lane and s.line <= m.line <= s.end
                       for s, _ in b.d.strokes)):
        return
    fn = c.target()
    l = p["local"]
    for a in arrows(b, c, l, m, name):
        ar = a.m
        move = phrase(b, a, c.result,
                      quote(f"the replacement String returned by {fn} moves to {name}."),
                      quote(f"move from {fn}’s result to {name} as a replacement."))
        cue = agreement(a, move)
        if (not cue or any(not condition(b, j, mark, cue) for j in (d, i, c.result) for mark in (m, ar))):
            continue
        left = [f"Rust drops the old value in {name} before replacing it.",
                f"{name} now owns the replacement String moved from {fn}’s result (requires mut on {name})."]
        right = [f"old value in {name} dropped.",
                 f"{name} gets the replacement String from {fn} (moved, requires mut on {name})."]

        def same(mark, seq, start, width):
            return [word[0] for word in seq[start:start + width]] == headings

        for supplied in (False, True):
            if supplied:
                left.insert(1, f"{name} receives the result of {fn}.")
                right.insert(1, f"Store the result of {fn} in {name}.")
            headings = [cue, "", ""] if supplied else [cue, cue]
            hit = t.match(list(map(quote, left)), list(map(quote, right)), context=same)
            if hit:
                yield [move, hit], list(prior), "replacement inside the selected match guard"


def receipts(b, i, c, d):
    for t, name in anchors(b, b.events[i]["place"]["local"]):
        m = t.m
        if (m.end != m.line or m.endpoints != (m.handle, None) or not anchored(b, m)
                or m.symbols[0].partition("@")[0] != name or not assignment(b, i, m.binding)
                or tuple(b.site(i)["span"]) not in b.d.tokens.get(m.handle, ())):
            continue
        if m.lane and b.events[d]["drop_live"]:
            yield from guarded(b, i, c, d, t, name)
        elif not dot(b, i, m) or not on_site(b, c.result, m):
            continue
        elif b.events[d]["drop_live"]:
            yield from numbered(b, i, c, d, t, name)
        else:
            yield from restored(b, i, c, d, t, name)


def call_reassignments(b):
    for i in b.kind["Assignment"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        proof = source(b, i)
        if proof:
            j, c, d = proof
            item = only(receipts(b, i, c, d))
            if item:
                hits, via, why = item
                record(b, [c.result, j, i], hits, why, via)
