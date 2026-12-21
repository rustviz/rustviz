"""Close only the tracking of the final Ref. Intermediate reborrows
and their storage kills do not gain credit from this singular cut.
"""
from rv3_borrows import issued, issue_store
from rv3_contact import access_name, column, on_site, resolved_use
from rv3_link_closure_returns import citation
from rv3_link_o_caller import token
from rv3_link_o_projections import binding
from rv3_link_o_reffields import access, lender
from rv3_link_parameter_patterns import supplied, pattern
from rv3_link_return_evidence import checked, contains, previous, receipt, segment, storage
from rv3_observe import only
from rv3_paths import check_path, outcomes, written_row
from rv3_transfers import using

CUT = "Tracking through the temporary ends before return."
LIVE = "The reference stays valid."
FULL = ["Before return, Rust stops tracking this reborrow through the temporary.",
        "The returned reference stays valid."]


def exact(t, path, full, short):
    # Keep the operation and the complete adjacent receipt together.
    # Require a unique reading even when two effects share a column.
    phrases = [[(path if j == 0 else "", text) for j, text in enumerate(seq)] for seq in (full, short)]
    if t.words == phrases:
        return citation(t, phrases)


def exact_use(b, n, m):
    """Either a bare parameter or an explicit dereference of this binding."""
    e = b.events[n]
    l = e["place"]["local"]
    v = b.v[l]
    if (not v["ref"] or v["immutable_ref"] or v["guard_ref"] or v["ty"] != b.v[0]["ty"]
            or e["place"]["projection"] != ["deref"] or e["fields"]
            or m.role != "arrow" or not m.hit or m.lane or m.line != m.end
            or m.column or m.binding or b.d.stroke_lanes.get(m.id) or not on_site(b, n, m)
            or m.endpoints[1] is not None or m.symbols[1] != "caller"):
        return
    h = m.endpoints[0]
    key = b.binding(m, h)
    if not binding(b, key, l) or key not in b.d.declared[h]:
        return
    name = column(b, l, m, 0)
    if (name != key.name or m.symbols[0].partition("@")[0] != name
            or access_name(b, n, m, 0) != "*" + name):
        return
    if b.source(n) == name:
        return token(b, n, m)
    x, y = b.site(n)["span"]
    use = only(u for u in b.d.hir["use"] if u[4:7] == (b.owner, key.start, key.stop)
               and x < u[0] < u[1] == y and u[-1] == name)
    if (use and b.source(n) == "&mut *" + name and resolved_use(b, l, list(use[:2]), True)
            and only(u for u in b.d.hir["address"] if u[4] == b.owner and u[:2] == (x, y))
            and {use[:2], (key.start, key.stop)} <= b.d.tokens[h]):
        return name


def anchors(b, n, cue):
    e = b.events[n]
    l = e["place"]["local"]
    if e["place"]["projection"] == ["deref"]:
        for t in b.overlays[0, l]:
            name = exact_use(b, n, t.m)
            if not name or not check_path(b, n, t.m, cue):
                continue
            if cue:
                tail = f"a mutable reborrow through {name}."
                full = ["this function returns " + tail, CUT, LIVE]
                short = ["the caller receives " + tail, CUT, LIVE]
            elif b.source(n) == name:
                full = [f"This function returns a mutable reference by reborrowing &mut *{name}.", *FULL]
                short = [f"The function returns a mutable reborrow of &mut *{name}.", CUT, LIVE]
            else:
                full = [f"This function returns a mutable reborrow through {name}.", *FULL]
                short = [f"The caller receives a mutable reborrow through {name}.", CUT, LIVE]
            if hit := exact(t, cue, full, short):
                yield hit
    elif found := access(b, n):
        _, key, _ = found
        for t in b.participants[l]:
            m = t.m
            if (m.role != "dot" or not m.hit or m.symbols[1] or m.endpoints != (m.handle, None)
                    or m.lane != b.d.stroke_lanes.get(m.id, "") or not check_path(b, n, m, cue)
                    or not (name := lender(b, n, m, key))):
                continue
            start = ("the" if cue else "The") + f" mutable borrow of {name} starts here."
            brief = f"{name} borrowed (mutable)."
            if cue:
                full = [start, "The caller receives a mutable reborrow.", CUT]
                short = [brief, *full[1:]]
            else:
                full = [start, f"The return value receives a mutable reference to {name}.", *FULL]
                short = [brief, f"Store a mutable reference to {name} in the return value.", CUT, LIVE]
            if hit := exact(t, cue, full, short):
                yield hit


def holder(b, i):
    """The named holder exists at the loan, including a destructured argument."""
    l = b.events[i]["place"]["local"]
    if b.v[l]["arg"]:
        start = only(b.peers([0, 0], "Parameter", dict(local=l, projection=[])))
        if start is not None and not b.defs[l] and b.reaches(start, i):
            return [start]
        return
    w = only(b.defs[l])
    if (w is None or not b.reaches(w, i) or b.events[w]["place"]["projection"]
            or b.rows[w]["lane"] != "normal" or not checked(b, b.events[w]["at"][0])):
        return
    j = issued(b, w)
    if j is not None and b.events[j]["kind"] == "Mut { kind: Default }":
        return [j, w]
    n = using(b, w)
    if n is None:
        return
    p = b.events[n]["place"]
    arg = only(b.peers([0, 0], "Parameter", dict(local=p["local"], projection=[])))
    if (arg is not None and b.v[p["local"]]["arg"] and pattern(b, arg)
            and b.reaches(arg, n) and (source := supplied(b, arg, n, w))
            and source[0].local == l and not source[2]):
        return [arg, n, w]


def supplying(b, o, root, head):
    """Resolve a sequence of intervening anonymous mutable reborrows."""
    via = []
    seen = set()
    i = root
    while i is not None and i not in seen:
        seen.add(i)
        q = b.events[i]
        w = issue_store(b, i)
        leg = segment(b, i, o.issue)
        if (w is None or receipt(b, w) != i or q["kind"] != "Mut { kind: Default }"
                or not leg or not contains(b, i, leg + o.path)
                or b.site(i) != b.site(root) or written_row(b, i) != written_row(b, o.issue)):
            return
        via.extend([i, w])
        if b.root(q["place"]["local"]):
            hit = only(anchors(b, i, head))
            if hit and (origin := holder(b, i)):
                return hit, via + origin
            return
        cut = storage(b, i, leg + o.path)
        if cut is None or cut == o.cut:
            return
        via.append(cut)
        i = previous(b, i)


def ordinary(b, o):
    if (b.defs[0] != [o.store] or len(b.blocks) != 1 or outcomes(b, 0)
            or b.events[o.issue]["kind"] != "Mut { kind: Default }"
            or not b.events[o.store]["auto_ref"]):
        return
    first = previous(b, o.issue)
    if first is not None and b.site(first) == b.site(o.issue):
        step = supplying(b, o, first, "")
        if step:
            hit, via = step
            return [hit], via + [o.issue, o.store]


def choice(b, o):
    """One post-merge storage death needs both incoming paths.

    Use the separate choice-output proof for the tested condition and
    its two reaching definitions. Never read the cut from just one arm.
    """
    try:
        from rv3_link_o_choiceoutputs import tail, selection, cuts
    except ModuleNotFoundError as error:
        if error.name != "rv3_link_o_choiceoutputs":
            raise
        return
    route = tail(b, o.issue)
    if not route or not (pair := selection(b, route[0], o.issue)):
        return
    ends = cuts(b, route[1])
    if not ends or len(ends) != 2 or ends[-1] != o.cut or not contains(b, route[1][0], o.path):
        return
    arms, (yes, no, control) = pair
    hits = []
    via = control + route[1] + ends[:-1]
    for (i, _), heading in zip(arms, (yes, no), strict=True):
        step = supplying(b, o, i, heading)
        if not step:
            return
        hit, witnesses = step
        hits.append(hit)
        via.extend(witnesses)
    if hits[0][0] != hits[1][0]:
        return hits, via
