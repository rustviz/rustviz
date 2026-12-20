"""Read two-phase calls whose arguments borrow the receiver.

The compiler supplies the reservation, shared loans, normal edges and
activation. The reader separately locates those events in the two
actual hover strings. A reference prepared for an overwritten receiver
needs a different proof, as does argument evaluation that can exit.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, mut_required
from rv3_calls import call
from rv3_inventory import loc
from rv3_link_address import reaches_call
from rv3_link_index import subscript
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import at_lender, reference, subject, unique_path
from rv3_link_phases import input_call, reservation, same_row
from rv3_observe import Body, only, pointer_targets
from rv3_paths import check_path


def argument(b, i):
    e = b.events[i]
    if e["kind"] != "Shared" or e["loan"] is None or not same_loan(b, e):
        return
    a = reference(b, i)
    j = sole(b, a, {"Move"}) if a is not None else None
    c = call(b, j) if j is not None else None
    if not c or c.args.get(1) != j or not reaches_call(b, i, c):
        return
    indexed = subscript(b, c.result)
    if indexed:
        if indexed.mutable or indexed.inputs() != (i, a, j):
            return
    elif (not input_call(b, a, j) or c.written[-1] != "method" or not c.block.get("method")
          or c.target() != c.function):
        return
    end = only(n for n in b.kind["LoanEnd"] if b.rows[n]["lane"] == "normal" and edge_matches(b, i, n))
    if end is None:
        return
    exit_call = call(b, end)
    if exit_call:
        r = b.events[exit_call.result]
        if r["successor"] != b.events[end]["successor"]:
            return
        release = exit_call.function
    else:
        k, n = b.events[end]["at"]
        if b.events[end]["successor"] != [k,n+1]:
            return
        release = None
    return (i, a, j, end), c, indexed, release


def steps(b, ph):
    """Account for every visit to this receiver on the way to the call.
    In particular a nested argument must finish before activation."""
    e = b.events[ph.reserve]
    l = e["place"]["local"]
    block, first = e["at"]
    target, stop = b.events[ph.activate]["at"]
    seen = set()
    intervals = []
    inside = None
    while block not in seen:
        seen.add(block)
        raw = b.blocks[block]
        if raw["cleanup"] or not raw["real"] or raw.get("invalid"):
            return
        last = stop if block == target else raw["end"][1]+1
        if first > last:
            return
        for p in range(first, last):
            for n in b.at.get(loc([block,p]), ()):
                op = b.events[n]
                if op["place"]["local"] != l or b.rows[n]["lane"] != "normal":
                    continue
                if n == ph.reserve or op["k"] == "ReferenceLastUse":
                    continue
                if op["k"] == "Borrow" and inside is None and op["place"] == e["place"]:
                    item = argument(b, n)
                    if not item:
                        return
                    intervals.append(item)
                    inside = item[0][-1]
                elif n == inside:
                    inside = None
                else:
                    return
        if block == target:
            if intervals and inside is None:
                return intervals
            return
        nxt = only(k for k, pos in raw["targets"] if b.blocks[k]["real"] and not b.blocks[k]["cleanup"])
        if nxt is None or b.pred[nxt,0] != {tuple(raw["end"])}:
            return
        block, first = nxt, 0


def clauses(b, ph, inputs, t, *, middle=None):
    m = t.m
    i = ph.reserve
    actor = subject(b, i, m)
    if not actor or not all(at_lender(b, n, m) for n in (*ph.cuts(),ph.end)):
        return
    arg = m if middle is None else middle.m
    if any(subject(b, indices[0], arg) != actor or not all(at_lender(b,n,arg) for n in indices)
           for indices, *_ in inputs):
        return
    name = ph.invoke.function
    why = ""
    place = b.events[i]["place"]
    if not place["projection"]:
        if not mut_required(b, m, place):
            return
        if m.column == m.binding.name:
            why = " (requires mut on " + m.column + ")"
        else:
            # Shadowed names can have a numbered header. The HIR
            # declaration and linked uses must agree on this row.
            key = m.binding
            if (b.d.shared.get((m.handle, m.line)) != key or key not in b.d.declared[m.handle]
                    or len(b.d.declared[m.handle]) < 2
                    or any(tuple(b.site(n)["span"]) not in b.d.tokens[m.handle]
                           for n in (i, *(ids[0] for ids,*_ in inputs)))):
                return
    first = [(f"The call needs a mutable reference to {actor}{why}.",
              f"The call needs mutable access to {actor}{why}.")]
    _, c, indexed, _ = inputs[0]
    if ph.method() and not indexed and len(c.block["arguments"]) == 1:
        # The displayed argument is the method of this very receiver.
        expr = f"{m.column}.{c.function}()"
        opening = f"{name} reserves a mutable borrow of {actor}."
        brief = (opening, f"{expr} can still read {actor}{why}.")
        full = (opening, f"Until the call starts, {expr} can read {actor}, but another mutable borrow is blocked{why}.")
        cue = t.words[0][0][0] if t.words[0] else ""
        if len((cue+" ".join(full)).split()) > 25:
            full = (opening, f"{expr} can read {actor}.", f"Another mutable borrow is blocked{why}.")
            if len((cue+" ".join(full)).split()) > 25:
                full = brief
        first.append((full, brief))
    required = [(i, first)]
    for (issue, _, _, end), c, indexed, release in inputs:
        start = [(f"{c.function} borrows {actor} immutably.",
                  f"Immutable borrow of {actor} for {c.function}.")]
        if indexed:
            start.append((f"Rust borrows {actor} immutably for {indexed.text}.",
                          f"Immutable borrow of {actor} for {indexed.text}."))
        required.append((issue,start))
        text = f"The immutable borrow of {actor} ends"
        required.append((end,[(text + (f" when {release} returns." if release else " here."),
                               text + (f" on return from {release}." if release else "."))]))
    action = [(f"{name} borrows {actor} mutably.", f"Mutable borrow of {actor} for {name}.")]
    endings = [f"The mutable borrow of {actor}"]
    if not ph.method():
        # A function can implicitly reborrow an &mut parameter too.
        # Require the old reference as its first argument and the
        # result of the read on that same reference as its second.
        if (place["projection"] != ["deref"] or len(inputs) != 1 or c.written is None
                or ph.invoke.written_position(1) != (1,2) or ph.invoke.args[1] != ph.move
                or ph.invoke.target() != name or not ph.invoke.argument(1)
                or ph.invoke.argument(1)[:2] != c.written[:2]
                or (second := ph.invoke.args.get(2)) is None or b.definition(second) != c.result):
            return
        action = [(f"This call borrows {actor} mutably.", f"Mutable borrow of {actor} for the call.")]
        endings = [endings[0] + " for " + m.column]
    required.append((ph.activate,action))
    required.append((ph.end,[(s+f" ends when {name} returns.",s+f" ends on return from {name}.") for s in endings]))
    return required


def match(b, t, required):
    heading = t.words[0][0][0] if t.words[0] else None
    if heading is None or not t.words[1] or heading != t.words[1][0][0]:
        return
    if not unique_path(b, required[0][0], t.m, heading):
        return
    if any(prefix and prefix != heading for seq in t.words for prefix,_ in seq):
        return
    citations = []
    for n,choices in required:
        if not check_path(b, n, t.m, heading):
            return
        def positions(seq, style):
            for index, (prefix,s) in enumerate(seq):
                for k,pair in enumerate(choices):
                    text = pair[style]
                    if isinstance(text, tuple):
                        # The second sentence qualifies the very same reservation.
                        # Cite the entire contiguous pair. No intervening heading.
                        if (s == text[0] and seq[index+1:index+len(text)] == [("", q) for q in text[1:]]):
                            yield index,k,prefix,len(text)
                        continue
                    if prefix and text.startswith(("The ", "This ", "Immutable ", "Mutable ")):
                        text = text[0].lower() + text[1:]
                    if text == s:
                        yield index,k,prefix,1
        left, right = [only(positions(seq,style)) for style,seq in enumerate(t.words)]
        if not left or not right or left[1:3] != right[1:3]:
            return
        citations.append((t.target,[left[0],left[3]],[right[0],right[3]]))
    return citations


def overlay(b, t):
    """Check the two physical shapes whose texts the browser joined.
    Both marks must resolve to the same code binding and source row."""
    m = t.m
    other = only(v.m for v in b.lines[m.line] if v.m.role == "call" and v.m.handle == m.handle)
    if (not other or not m.hit or not other.hit or other.words != m.words
            or other.endpoints != m.endpoints or other.symbols != m.symbols
            or other.column != m.column or other.end != m.end or other.lane != m.lane
            or b.binding(other, other.handle) != m.binding):
        return False
    nodes = [e for e in b.d.panel.iter() if e.get("data-rv-id") in (m.id,other.id)]
    dot = only(e for e in nodes if e.get("data-rv-id") == m.id)
    glyph = only(e for e in nodes if e.get("data-rv-id") == other.id)
    if (dot is None or glyph is None or dot.tag.rsplit("}",1)[-1] != "circle"
            or glyph.tag.rsplit("}",1)[-1] != "use"
            or any(e.get("transform") or e.get("data-hash") != m.handle or
                   b.d.physical.get(int(e.get("data-rv-line",0))) != m.line for e in nodes)):
        return False
    x,y = dot.get("cx"),dot.get("cy")
    return (x and y and (x,y) == (glyph.get("x"),glyph.get("y"))
            and float(x) == b.d.axes.get(m.handle)
            and float(y)+5 == b.d.baselines.get(m.line))


def through_result(b):
    """On the same path, a receiver can stay borrowed into a saved result.

    Check the full, explicitly qualified sequence on the dot. The
    release must occur inside the actual normal successor of the method.
    """
    from rv3_contact import on_site
    from rv3_link_active_inputs import duration, identified, shown
    from rv3_link_phases import needs, phases, uninterrupted
    from rv3_link_updates import dot
    from rv3_observe import quote

    for i in b.kind["Reservation"]:
        q = b.events[i]
        place = q["place"]
        if (b.reasons[i] or b.rows[i]["rule"] or place["projection"]
                or same_row(b, i) != [i] or not same_loan(b, q)):
            continue
        ph = phases(b, i)
        if (not ph or not ph.method() or ph.end is not None or not uninterrupted(b, ph)
                or duration(b, ph) != "past return"):
            continue
        end = only(n for n in b.kind["LoanEnd"] if b.rows[n]["lane"] == "normal" and edge_matches(b, i, n))
        if end is None:
            continue
        stop = b.events[end]
        block, instruction = stop["at"]
        result = b.events[ph.invoke.result]
        at = tuple(result["at"])
        if (result["successor"] != [block, 0] or b.pred.get((block, 0)) != {at}
                or stop["successor"] != [block, instruction+1]):
            continue
        for t in b.participants[place["local"]]:
            m = t.m
            actor = subject(b, i, m)
            if (not actor or not dot(b, i, m) or not identified(b, ph, m)
                    or not mut_required(b, m, place) or not on_site(b, end, m)
                    or not all(at_lender(b, j, m) for j in ph.cuts())):
                continue
            # A joined call may also carry an activation. Require the
            # actual three clauses to be present together on this dot.
            element = only(e for e in b.d.panel.iter() if e.get("data-rv-id") == m.id)
            if (element is None or any(element.get("data-tooltip-" + attr) != words
                                       for attr,words in zip(("text","brief"), m.words))):
                continue
            name = ph.invoke.function
            opening = shown(b, ph, t, *needs(actor, " (requires mut on " + actor + ")"))
            active = shown(b, ph, t,
                           quote(f"at the {name} call, the mutable borrow of {actor} blocks direct access until it ends."),
                           [quote(f"mutable borrow of {actor} at the {name} call."), quote("Direct access blocked.")])
            closing = shown(b, ph, t, quote(f"the mutable borrow of {actor} ends here."),
                            quote(f"the mutable borrow of {actor} ends."))
            if not opening or not active or not closing:
                continue
            receipts = (opening, active, closing)
            heading = t.words[0][opening[1][0]][0]
            if (not heading or not check_path(b, end, m, heading)
                    or any(seq[item[s][0]][0] != heading for s,seq in enumerate(t.words,1) for item in receipts)
                    or any(a[s][0] + a[s][1] != c[s][0] for a,c in zip(receipts, receipts[1:]) for s in (1,2))):
                continue
            b.record(ph.cuts(), list(receipts), "receiver activated and live past method return",
                     via=[ph.invoke.result, end])
            break


def multiline(b, ph, inputs, inspect):
    """A method, its argument's method and the outer closing row.

    The HIR call span determines both outer rows. The autoref and
    release inside the argument must share one overlaid dot and call.
    A relay of the result or an independent last use can also appear
    there. Neither receives credit from this interval.
    """
    if len(inputs) != 1 or not ph.method():
        return
    (ids, inner, indexed, release), = inputs
    outer = ph.invoke
    if (indexed or not inner.written or release != inner.function
            or not outer.written or outer.target() != outer.function):
        return
    a, z, first, last = outer.written[:4]
    x, y, row, stop = inner.written[:4]
    if (not first < row == stop < last or not a < x < y < z
            or [a, z] != outer.site["span"] or [x, y] != inner.site["span"]
            or any(b.site(n)["span"] != [a, z] for n in (ph.activate, ph.move, ph.end))
            or not any(arg and arg[0] <= x < y <= arg[1]
                       for arg in (outer.argument(pos) for pos in range(1, outer.written[-2])))):
        return
    local = b.events[ph.reserve]["place"]["local"]

    def dot(line):
        hit = only(t for t in b.participants[local]
                   if t.m.role == "dot" and t.m.hit and not t.m.lane
                   and t.m.line == line == t.m.end and t.m.handle
                   and t.m.endpoints == (t.m.handle, None))
        if not hit:
            return
        m = hit.m
        point = only(e for e in b.d.panel.iter() if e.get("data-rv-id") == m.id)
        if (point is not None and point.tag.rsplit("}", 1)[-1] == "circle"
                and point.get("data-hash") == m.handle and not point.get("transform")
                and b.d.physical.get(int(point.get("data-rv-line", 0))) == line
                and float(point.get("cx", "nan")) == b.d.axes.get(m.handle)
                and float(point.get("cy", "nan")) + 5 == b.d.baselines.get(line)):
            return hit

    start, mid, end = map(dot, (first, row, last))
    if not (start and mid and end):
        return
    key = start.m.binding
    if (not key or (key.body, key.local) != (b.body, local)
            or any(t.m.handle != start.m.handle or t.m.binding != key or t.m.symbols != start.m.symbols
                   or b.binding(t.m, t.m.handle) != key or t.m.column != start.m.column
                   or any(prefix for seq in t.words for prefix, _ in seq)
                   for t in (start, mid, end))):
        return
    need = clauses(b, ph, inputs, start, middle=mid)
    if not need:
        return
    opening = match(b, start, need[:1])
    read = match(b, mid, need[1:3])
    if not opening or not read or any(len(seq) != opening[0][s][1] for s,seq in enumerate(start.words, 1)):
        return
    if not overlay(b, mid) or any(read[0][s][0] >= read[1][s][0] for s in (1, 2)):
        if inspect:
            b.d.flag(mid.m, "multiline receiver input", [ph.reserve, ids, ph.activate, read])
        return
    if any(not check_path(b, n, end.m, "") for n in (ph.activate, ph.move, ph.end)):
        return
    for style, seq in enumerate(end.words):
        if [s for _, s in seq] != [choices[0][style] for _, choices in need[3:]]:
            return
    if inspect:
        b.d.stats["multiline receiver input"] += 1
    else:
        close = (end.target, [0, 2], [0, 2])
        b.record(ph.cuts(), [*opening, *read, close], "receiver activated after multiline input",
                 via=[*ids, ph.end], rows={last: "closing row of the outer method call"})


def nested(b, inspect=False):
    if not inspect:
        through_result(b)
    for i in b.kind["Reservation"]:
        e = b.events[i]
        if e["place"]["projection"] not in ([],["deref"]) or same_row(b,i) != [i]:
            continue
        ph = reservation(b, i)
        if not ph or ph.end is None or not same_loan(b, e):
            continue
        inputs = steps(b, ph)
        if not inputs:
            continue
        multiline(b, ph, inputs, inspect)
        for t in b.participants[e["place"]["local"]]:
            m = t.m
            if m.role != "dot" or m.line != m.end or m.endpoints != (m.handle,None):
                continue
            required = clauses(b, ph, inputs, t)
            if not required:
                continue
            result = match(b, t, required)
            if not result:
                continue
            ordered = all(sum(x[s]) <= y[s][0] for x,y in zip(result, result[1:]) for s in (1,2))
            joined = overlay(b, t)
            if inspect:
                if not joined:
                    b.d.flag(m, "two-phase call overlay", [i, ph.activate])
                if not ordered:
                    b.d.flag(m, "two-phase call order", [i, ph.activate, result])
                elif joined:
                    b.d.stats["two-phase call order"] += 1
            elif ordered and joined:
                via = [j for ids,*_ in inputs for j in ids]
                b.record(ph.cuts(),result,"receiver reserved and activated around shared inputs",
                         via=[*via,ph.end])


def consecutive_positions(seq, actor, invoked, style):
    """Check chronology only, without giving any row credit here.
    A later release or an explicit reference to the result must not
    appear before the activation of the one receiver on this row."""
    begin = (("the call needs a mutable reference to ", "the new value needs a mutable reference to "),
             ("the call needs mutable access to ", "the new value needs a mutable borrow of "))[style]
    reserve = []
    active = []
    ends = []
    uses = []
    for pos, (_, clause) in enumerate(seq):
        text = clause[:1].lower() + clause[1:]
        if any(text == prefix + actor + "." or text.startswith(prefix + actor + " (requires mut on ")
               for prefix in begin):
            reserve.append(pos)
        if invoked is None:
            action = (f"the mutable borrow of {actor} takes effect as the reference enters the new value.",
                      f"mutable borrow of {actor} during construction.")[style]
            if text == action:
                active.append(pos)
        else:
            direct = (f"at the {invoked} call, the mutable borrow of {actor} blocks direct access until it ends.",
                      f"mutable borrow of {actor} at the {invoked} call.")[style]
            method = (f"{invoked} borrows {actor} mutably.", f"mutable borrow of {actor} for {invoked}.")[style]
            if text in (method, direct):
                active.append(pos)
            if f"{invoked}’s result for {actor}" in clause and any(
                    word in text for word in ("reborrow", "takes ownership", "move from ")):
                uses.append(pos)
        if text.startswith(f"the mutable borrow of {actor} ends ") or text == f"the mutable borrow of {actor} ends.":
            ends.append(pos)
    if reserve and active and ends:
        return reserve, active, uses, ends


def consecutive(b):
    """Independent negative check on same-block reserve/activation pairs.
    There is no intervening branch where an argument can cancel this loan.
    Distinguish those from loans killed by a write to the saved receiver."""
    for i in b.kind["Reservation"]:
        e = b.events[i]
        if e["loan"] is None or not same_loan(b, e) or same_row(b, i) != [i]:
            continue
        block, p = e["at"]
        at = b.raw["loans"][e["loan"]]["activate"]
        if at is None or at[0] != block or at[1] <= p:
            continue
        a = only(j for j in b.kind["Activation"] if b.events[j]["loan"] == e["loan"]
                 and b.events[j]["at"] == at and b.events[j]["place"] == e["place"])
        if a is None:
            continue
        c = call(b, a)
        if c and (not c.written or c.written[-1] != "method" or not c.block.get("method")):
            continue
        ends = [j for j in b.kind["LoanEnd"] if b.rows[j]["lane"] == "normal" and edge_matches(b, i, j)]
        for t in b.participants[e["place"]["local"]]:
            m = t.m
            actor = subject(b, i, m)
            if not actor or not at_lender(b,a,m) or not any(at_lender(b,n,m) for n in ends):
                continue
            for mode, seq in enumerate(t.words):
                result = consecutive_positions(seq, actor, c.function if c else None, mode)
                if result is None:
                    continue
                reserve, active, uses, released = result
                if max(reserve) >= min(active) or max(active) >= min(released) or any(
                        not max(active) < pos < min(released) for pos in uses):
                    b.d.flag(m, "receiver chronology", [i,a,mode,result])
                else:
                    b.d.stats["receiver chronology"] += 1


def candidate(text):
    return ("call needs " in text or " can read " in text or "new value needs " in text) and "mutable borrow" in text


def inspect(d):
    if not any(candidate(m.words[0]) or " reserves a mutable borrow of " in m.words[0]
               or "call needs a mutable reference" in m.words[0]
               for m in d.marks if m.role == "dot"):
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        if any(e["k"]=="Reservation" for e in raw["events"]):
            b = Body(d,raw,targets)
            nested(b, True)
            consecutive(b)
