"""A two-phase call whose argument evaluation can leave through ?.

Follow the reservation up to rustc's switch. Only Continue may carry
the reserved input to the method. Break has to lose the very same loan
at a different edge, before extracting the residual.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, mut_required
from rv3_boundaries import edges
from rv3_contact import column, on_site
from rv3_inventory import loc, region_points
from rv3_link_issuance import paired, reference, subject
from rv3_link_phases import input_call, needs, reservation, returning, same_row
from rv3_link_try import alternatives, operator
from rv3_observe import only, quote
from rv3_paths import check_path, direct_outcome, written_row


def receiver(b, n, m):
    """Resolve even a closure's debug span covering 'mut name'."""
    p = b.events[n]["place"]
    l = p["local"]
    if name := subject(b, n, m):
        if p["projection"] == ["deref"]:
            return name, ""
        if not p["projection"] and mut_required(b, m, p):
            return name, f" (requires mut on {name})"
        return
    site = b.site(n)
    key = m.binding
    if (p["projection"] or b.body == b.owner or not key or not b.v[l]["user"]
            or m.role != "dot" or m.endpoints != (m.handle, None) or m.end != m.line
            or not on_site(b, n, m) or column(b, l, m) != key.name
            or site["macros"] or site["span"] != site["callsite"]
            or b.v[b.events[n]["store"]["local"]]["ty"] != "&mut " + b.v[l]["ty"]):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == site["span"])
    token = only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[-1] == key.name
                 and key.start < h[0] < h[1] == key.stop)
    if (not token or not use or use[5:7] != token[:2] or use[-1] != key.name
            or b.d.source[key.start:token[0]].strip() != b"mut" or token[:4] + (1,) not in b.d.hir["editable"]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    debug = only(v for v in b.v[l]["names"] if not v["place"]["projection"])
    if debug and debug["source"]["span"] == [key.start, key.stop] and debug["name"] == key.name:
        return key.name, f" (requires mut on {key.name})"


def chain(b, start, stop, live, prev=None):
    """The only normal path, with no side entrances, within one region."""
    seen = set()
    here = tuple(start)
    while here in live and here not in seen:
        block = b.blocks[here[0]]
        if (block["cleanup"] or not block["real"]
                or prev is not None and not here[1] and b.pred.get(here) != {prev}
                or here[1] and prev is not None and prev != (here[0], here[1] - 1)):
            return
        seen.add(here)
        if list(here) == stop:
            return seen
        if block.get("invalid") and list(here) == block["end"]:
            return
        prev, here = here, only(edges(b, list(here)))


def split(b, ph):
    c = ph.invoke
    first = b.events[ph.reserve]
    place = first["place"]
    if (not ph.method() or ph.end is None or c.written[2] != c.written[3]
            or len(c.block["arguments"]) != c.written[-2]):
        return
    a, z = c.site["span"]
    nested = only(h for h in b.d.hir["question"] if h[4] == b.owner and a < h[0] < h[1] < z)
    if not nested:
        return
    x, y = nested[:2]
    slot = only(h for h in b.d.hir["argument"] if h[4:6] == (b.owner, c.written[5])
                and h[6] and h[0] <= x < y <= h[1])
    if (not slot or slot[6] >= len(c.block["arguments"])
            or list(slot[:2]) != c.block["arguments"][slot[6]]["span"]):
        return
    j = only(r for r in b.kind["CallResult"] if b.events[r]["callee"] == "std::ops::Try::branch"
             and b.site(r)["span"] == [x, y])
    data = j is not None and operator(b, j)
    legs = data and alternatives(b, data[0])
    if not legs:
        return
    good, bad, test = legs
    stop = b.events[test[0]]["at"]
    live = set(region_points(b.raw["indexed"].get(str(first["region"]), "")))
    before = chain(b, first["at"], stop, live)
    if not before or tuple(b.events[j]["at"]) not in before:
        return
    dest = edges(b, stop)
    if len(dest) != 2:
        return
    outcomes = {}
    for k, pos in dest:
        outcome = direct_outcome(b, stop[0], k)
        if pos or not outcome or outcome[0] != "variant" or outcome[4] != test[1]:
            return
        outcomes[outcome[1]] = (k, pos)
    if set(outcomes) != {"Break", "Continue"}:
        return
    ends = [n for n in b.kind["LoanEnd"] if b.events[n]["loan"] == first["loan"]
            and b.rows[n]["lane"] == "normal"]
    cancel = only(n for n in ends if n != ph.end)
    if cancel is None or not edge_matches(b, ph.reserve, cancel):
        return
    e = b.events[cancel]
    if (tuple(e["at"]) != outcomes["Break"] or b.site(cancel)["span"] != [y - 1, y]
            or edges(b, e["at"]) != [tuple(e["successor"])]
            or e["successor"] != [b.events[bad[0]]["at"][0], 0]
            or tuple(e["at"]) not in live or tuple(e["successor"]) in live
            or tuple(b.events[ph.end]["successor"]) in live):
        return
    after = chain(b, outcomes["Continue"], b.events[ph.activate]["at"], live, tuple(stop))
    if (not after or before & after or tuple(b.events[good[0]]["at"]) not in after
            or tuple(e["at"]) in before | after
            or any(loan == first["loan"] and tuple(pt) in before | after | {tuple(e["at"])}
                   for pt, loan in b.raw["region_exits"])):
        return
    visits = [n for pt in before | after for n in b.at.get(loc(pt), ())
              if b.events[n]["place"]["local"] == place["local"] and b.rows[n]["lane"] == "normal"
              and n not in (ph.reserve, ph.activate, ph.end)]
    via = [j, *data[1:], *test, *good, *bad, ph.end, cancel]
    if visits:
        # The earlier argument read must already be over at the split.
        i = only(n for n in visits if b.events[n]["k"] == "Borrow")
        if (i is None or b.events[i]["place"] != place or b.events[i]["kind"] != "Shared"
                or b.events[i]["loan"] is None or b.site(i)["span"][0] < slot[0]):
            return
        store = reference(b, i)
        used = sole(b, store, {"Move"}) if store is not None else None
        read = used is not None and input_call(b, store, used)
        if (not read or read.written[-1] != "method" or read.args.get(1) != used
                or read.site["span"][1] > x or not b.events[used]["move_out"]
                or not b.events[used]["copy_type"] or not b.events[store]["auto_ref"]):
            return
        end = returning(b, i, read)
        if (end is None or set(visits) != {i, end}
                or tuple(b.events[i]["at"]) not in before or tuple(b.events[end]["at"]) not in before):
            return
        via.extend([i, store, used, end, read.result])
        return nested, cancel, via, (i, read.function)
    return nested, cancel, via, None


def selected(b, m, nested, arm):
    if not m.lane:
        return True
    # In a closure the HIR owner is the enclosing item. Disambiguate
    # by this call's exact question span and the lowered pattern.
    leg = only(h for h in b.d.hir["lowered"] if h[4] == b.owner and f"{h[5]}.{h[6]}" == m.lane)
    a, z, line, stop = nested[:4]
    span = (z - 1, z) if arm == "Break" else (a, z)
    return (leg and leg[7:11] == nested[:4] and leg[:2] == span and line == m.line == stop
            and leg[-2:] == ("question", arm) and b.d.on_branch(m))


def qualified(b, t, event, prefixes, explain, brief, *, carried=False):
    def exact(m, seq, j, w):
        prefix = seq[j][0]
        return (prefix in prefixes and check_path(b, event, m, prefix)
                and all(p == prefix or carried and not p for p, _ in seq[j+1:j+w]))
    hit = t.match(explain, brief, context=exact)
    if hit and t.words[0][hit[1][0]][0] == t.words[1][hit[2][0]][0]:
        return hit


def receipts(b, ph, proof, t, name, why):
    nested, cancel, via, read = proof
    start = paired(b, ph.reserve, t, *needs(name, why))
    if not start or t.m.lane or any(j for j, _ in start[1:]):
        return
    cites = [start]
    if read:
        i, inner = read
        if subject(b, i, t.m) != name:
            return
        hit = qualified(b, t, i, {""},
                        [quote(f"{inner} borrows {name} immutably."),
                         quote(f"The immutable borrow of {name} ends when {inner} returns.")],
                        [quote(f"Immutable borrow of {name} for {inner}."),
                         quote(f"The immutable borrow of {name} ends on return from {inner}.")])
        if not hit or any(pos != 1 for pos, _ in hit[1:]):
            return
        cites.append(hit)
    branch = {"When ? takes the early exit, ": "When ? succeeds, ",
              "When one ? succeeds and the next fails, ": "After two ? operations succeed, ",
              "On each pass where ? fails, ": "On each pass where ? succeeds, "}
    exits, entries = [], []
    body = f"the mutable borrow of {name} ends"
    outer = ph.invoke.function
    for u in b.participants[t.m.binding.local]:
        m = u.m
        if (m.role != "dot" or m.handle != t.m.handle or m.endpoints != t.m.endpoints
                or m.binding != t.m.binding or m.column != t.m.column
                or m.line != m.end or m.line != t.m.line or not m.lane and u is not t):
            continue
        if selected(b, m, nested, "Break") and written_row(b, cancel) == m.line:
            hit = qualified(b, u, cancel, branch, quote(body + " here."), quote(body + "."))
            if hit:
                exits.append((u, hit))
        if selected(b, m, nested, "Continue"):
            beginning = "[Tt]" if m.lane else "t"
            hit = qualified(b, u, ph.activate, branch.values(),
                            [quote(f"this call borrows {name} mutably."),
                             beginning + quote(f"he mutable borrow of {name} ends when {outer} returns.")],
                            [quote(f"mutable borrow of {name} for the call."),
                             beginning + quote(f"he mutable borrow of {name} ends on return from {outer}.")],
                            carried=bool(m.lane))
            if hit:
                entries.append((u, hit))
    if len(exits) != 1 or len(entries) != 1:
        return
    (fail, stop), (good, action) = exits[0], entries[0]
    failed = fail.words[0][stop[1][0]][0]
    if (branch[failed] != good.words[0][action[1][0]][0]
            or any((prefix == "On each pass, ") != failed.startswith("On each pass ")
                   or prefix not in ("", "On each pass, ") for (prefix, _), *_ in t.words)
            or any(u is t and j < (3 if read else 1)
                   for u, hit in (exits[0], entries[0]) for j, _ in hit[1:])):
        return
    cites.extend([stop, action])
    i, a, k, n = ph.cuts()
    b.record([i, a], cites, "mutable input reserved across a fallible argument", via=via+[k, n])
    b.record([k, n], cites, "reserved input activated only after ? succeeds", via=via+[i, a])


def fallible_calls(b):
    for i in b.kind["Reservation"]:
        if b.rows[i]["rule"] or b.reasons[i] or same_row(b, i) != [i]:
            continue
        ph = reservation(b, i)
        if not ph or any(b.rows[n]["rule"] or b.reasons[n] for n in ph.cuts()):
            continue
        proof = split(b, ph)
        if proof:
            for t in b.participants[b.events[i]["place"]["local"]]:
                if answer := receiver(b, i, t.m):
                    receipts(b, ph, proof, t, *answer)
                    if b.reasons[i]:
                        break
