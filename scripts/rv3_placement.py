"""Structural last check on *every* candidate citation.

The individual readers recover the effect, subject and edge. Independently
of the wording, require a source position in the current body and a
physical connection to an operand of this inference. Record any use of a
different instruction's span or column. An arrow going to the caller has
no destination column. It can support returning the value in this body,
never a claim in the caller.
"""
from rv3_paths import written_row
from rv3_observe import only


def local(b,n):
    return b.events[n]["place"]["local"]


def is_function(b, indices, m, binding):
    """The printed name of a function can be a local in another item.

    Do not treat such a function glyph as an arrow *from* that local.
    Check the actual callee and output place and require the matching
    source token. Overloaded operators have no written function name.
    """
    from rv3_calls import call
    from rv3_arguments import operator
    if (m.role!="arrow" or len(m.endpoints)!=2 or not b.binding(m,m.endpoints[1])
            or binding.body==b.body or binding.body not in b.d.bodies):
        return False
    op = only(i for i in indices if b.events[i]["k"]=="CallResult")
    if op is None or b.binding(m,m.endpoints[1]).local!=local(b,op):
        return False
    c = call(b,op)
    if not c or c.function!=binding.name:
        return False
    if not c.written:
        return bool(operator(b,c))
    return any(t.m.role=="fn" and t.m.line==m.line and t.m.endpoints==m.endpoints
               and t.m.lane==m.lane and c.written[6:8] in b.d.tokens.get(t.m.handle,())
               for t in b.target)


def in_closure(b, reading, spans, expected):
    """The column belongs to the captured variable. The sentence
    explicitly designates the *inner* body on a row of that body.
    The capture reader has already matched the debug place to a field.
    """
    if (not expected or b.raw["kind"]!="Closure" or reading.m.binding!=expected
            or expected.body==b.body or reading.m.role!="dot"):
        return False
    for (start,size),seq in zip(spans,reading.words,strict=True):
        if not all(prefix=="Inside the closure, " for prefix,_ in seq[start:start+size]):
            return False
    return True


def capture_dot(b, mark, key, ranges):
    """An outer binding on its own physical dot and two real spans."""
    if not mark or len(ranges) != 2 or not key or key.body == b.body:
        return False
    m = mark.m
    if (not m.hit or m.role != "dot" or m.line != m.end or m.lane or b.d.stroke_lanes.get(m.id)
            or not b.d.on_branch(m) or m.endpoints != (m.handle, None) or m.binding != key
            or b.d.chosen.get(m.handle) != key or b.d.columns.get(m.handle) != key.name
            or m.column != key.name):
        return False
    return all(size > 0 and 0 <= start <= len(seq)-size
               for (start, size), seq in zip(ranges, mark.words, strict=True))


def inner_closure(b, indices, citations, key, parent):
    """Opt in for one explicit inner-closure caption on the creator's dot.

    The reader has to trace the field through both environments. Here
    verify both unique construction sites, HIR nesting and the two
    explicit prefixes. A missing ordinary prefix never opts into this.
    """
    from rv3_captures import closure_at
    from rv3_inventory import loc
    if (not key or isinstance(key, dict) or len({key.body, parent, b.body}) != 3 or b.owner != key.body
            or len(citations) != 1 or not indices):
        return False
    num, *ranges = citations[0]
    mark = b.by_target.get(num)
    if not capture_dot(b, mark, key, ranges):
        return False
    if any(b.events[n]["k"] not in ("Borrow", "LoanEnd") or written_row(b, n) != mark.m.line
           for n in indices):
        return False
    for (start, size), seq in zip(ranges, mark.words, strict=True):
        if any(head != "Inside the inner closure, " for head, _ in seq[start:start+size]):
            return False
    for outer, child in ((key.body, parent), (parent, b.body)):
        built = only((p, e) for p, raw in b.d.bodies.items()
                     for e in raw["events"] if closure_at(e) == child)
        if not built or built[0] != outer or built[1]["k"] != "Assignment":
            return False
        site = b.d.bodies[outer]["sites"][loc(built[1]["at"])]
        raw = b.d.bodies[child]
        boundary = only(r for r in b.d.hir["body"] if r[4] == outer)
        body = only(r for r in b.d.hir["body"] if r[4] == child)
        form = only(r for r in b.d.hir["closure"] if r[:2] == tuple(site["span"]))
        if (raw["kind"] != "Closure" or not boundary or not body or not form
                or site["macros"] or site["callsite"] != site["span"]
                or not boundary[0] < form[0] == raw["source"]["span"][0] < raw["source"]["span"][1]
                <= body[0] < body[1] <= form[1] <= boundary[1]
                or not body[2] <= mark.m.line <= body[3]):
            return False
    return True


def whole_captures(b, indices, citations, expected):
    """One intact receiver, one dot for each by-value field in slot order."""
    from rv3_destruction import single_runtime
    from rv3_link_captured import construction, environment
    from rv3_transfers import noncopy
    if (len(indices) != 2 or b.raw["kind"] != "Closure" or b.v[1]["ref"]
            or len(expected) != len(citations) or len(expected) < 2
            or set(expected) != {n for n, *_ in citations}):
        return False
    i, n = indices
    e = b.events[i]
    if (e["k"] != "DropSite" or b.events[n]["k"] != "RuntimeDrop"
            or e["place"] != dict(local=1, projection=[]) or e["absent"] or not e["arrivals"]
            or any(not r["whole"] or r["absent"] or r["parts"] for r in e["arrivals"])
            or single_runtime(b, i) != n or not (built := construction(b))):
        return False
    outer, _, ops = built
    slots = list(environment(b))
    if (len(slots) != len(ops) or len(ops) != len(citations)
            or b.v[1].get("drop_fields") != list(range(len(ops)))
            or len({s.binding.local for s in slots}) != len(slots)):
        return False
    for idx, (target, *spans) in enumerate(citations):
        f = only(s for s in slots if s.operand == ops.get(idx))
        t = b.by_target.get(target)
        if (not f or f.by_ref or f.through or not noncopy(outer.events[f.operand])
                or f.binding != expected[target] or not capture_dot(b, t, f.binding, spans)
                or any(written_row(b, j) != t.m.line for j in indices)
                or not in_closure(b, t, spans, f.binding)):
            return False
    return True


def temporary_pair(b, indices, citations, maker, rows):
    """A local connection for one unbound receipt and its whole drop.

    The caller must prove the source, both captions and the particular
    exit. Never install this connection as a general temporary binding.
    """
    from rv3_destruction import single_runtime
    site, run = indices
    value = b.events[maker]
    if (b.events[site]["k"] != "DropSite" or b.events[run]["k"] != "RuntimeDrop"
            or b.events[site]["place"]["projection"] or b.definition(site) != maker
            or single_runtime(b, site) != run
            or any(b.rows[n]["lane"] != "normal" for n in (maker, site, run))):
        return False
    for target, *spans in citations:
        t = b.by_target.get(target)
        if (not t or len(spans) != 2
                or any(start < 0 or size < 1 or start + size > len(seq)
                       for (start, size), seq in zip(spans, t.words, strict=True))):
            return False
    first, last = [b.by_target[c[0]].m for c in citations]
    h = last.handle
    key = b.body, local(b, maker)
    d = b.d
    if (not h or last.role != "dot" or last.endpoints != (h, None) or first.id == last.id
            or not d.columns.get(h, "").startswith("(temporary") or last.column != d.columns[h]
            or not last.symbols[0] or last.symbols[1] or h not in d.axes
            or h in d.chosen or h in d.temp_bindings or d.declared.get(h) or key in d.iterators
            or d.temp_options.get(h) and key not in d.temp_options[h]
            or first.line != written_row(b, maker)
            or last.line != written_row(b, site) and not (rows or {}).get(last.line)):
        return False
    incoming = [t.m.id for t in b.target if t.m.role == "arrow" and t.m.endpoints[1] == h]
    if value["k"] == "CallResult" and value["op"] == "Call":
        if (first.role != "arrow" or first.endpoints != (None, h)
                or first.symbols[1] != last.symbols[0] or incoming != [first.id]):
            return False
    elif (value["k"] != "Assignment" or value["op"] != "Aggregate" or incoming
          or first.role != "dot" or first.handle != h or first.column != last.column
          or first.endpoints != last.endpoints or first.symbols != last.symbols):
        return False
    for m in (first, last):
        if (m.binding or b.binding(m, h) or not m.hit or m.line != m.end or not d.on_branch(m)
                or d.stroke_lanes.get(m.id, m.lane) != m.lane):
            return False
        if m.lane and m.id not in d.stroke_lanes:
            for leg in m.lane.split("/"):
                arm = d.legs.get((b.body, leg))
                if not arm or not arm[2] <= m.line <= arm[3]:
                    return False
        if m.role == "dot":
            # Some arm exits have no touching stroke. An off-axis dot
            # cannot silently become a dot on the main column.
            centers = {float(pt.get("cx")) for node in d.panel.iter()
                       if node.get("data-rv-id") == m.id and node.get("data-rv-kind") == "dot"
                       for pt in node.iter() if pt.get("cx") is not None}
            # A middle arm can itself run down the column axis. In
            # that case require a touching stroke in the same lane.
            if (len(centers) != 1 or not m.lane and d.axes[h] not in centers
                    or m.lane and d.axes[h] in centers and m.id not in d.stroke_lanes):
                return False
    return True


def locations(b,indices,citations,*,via=(),related=(),rows=None,capture=None,unbound=None,static_note=None,
              numbered=None,signature=None,parameter_drop=None,loop_operand=None,temporary_drop=None,
              returned_capture=None,capture_arm=None,nested_parent=None,temporary_arm=None,
              temporary_chain=None,temporary_inputs=None):
    """Additional premises never receive their own credit here.

    via is a sequence of related occurrence numbers. related is a list
    of local indices resolved by HIR binding or an explicit MIR chain.
    rows supplies additional source rows whose placement was verified
    separately by the rule, with a reason for each.
    """
    if returned_capture is not None:
        if (len(indices) != 1 or len(citations) != 1 or related or rows or None in via
                or any(x is not None for x in (capture, unbound, static_note, numbered, signature, parameter_drop,
                 loop_operand, temporary_drop, capture_arm, nested_parent, temporary_arm,
                 temporary_chain, temporary_inputs))):
            return None
    if temporary_inputs is not None:
        # Independent identity for two same-line argument temporaries.
        # Neither the options nor the visible order alone suffice.
        if (rows or related or None in via or any(x is not None for x in
                (capture, unbound, static_note, numbered, signature, parameter_drop, loop_operand, temporary_drop, capture_arm, nested_parent,
                 temporary_arm, temporary_chain))):
            return None
        from rv3_cut_pairs import placed
        if not placed(b, indices, citations, list(via), temporary_inputs):
            return None
    if capture_arm is not None:
        if (len(citations)!=1 or related or rows or any(x is not None for x in
                (capture, unbound, static_note, numbered, signature, parameter_drop, loop_operand, temporary_drop))):
            return None
    if loop_operand is not None:
        # This separate proof is restricted to a specific move into
        # a call with one source dot and its matching call arrow.
        if (loop_operand not in indices or b.events[loop_operand]["k"] != "Move"
                or len(indices) != 3 or [b.by_target[r[0]].m.role for r in citations] != ["dot", "arrow"]):
            return None
    if nested_parent is not None or isinstance(capture, dict):
        if (related or rows or any(x is not None for x in
                (unbound, static_note, numbered, signature, parameter_drop, loop_operand, temporary_drop, capture_arm))):
            return None
        if nested_parent is not None:
            if not inner_closure(b, indices, citations, capture, nested_parent):
                return None
        elif not whole_captures(b, indices, citations, capture):
            return None
    inputs = [n for n in via if n is not None]
    if temporary_drop is not None:
        if (any(x is not None for x in (numbered, signature, parameter_drop, loop_operand,
                                        capture, unbound, static_note))
                or len(indices) != 2 or len(citations) != 2 or temporary_drop not in inputs
                or not temporary_pair(b, indices, citations, temporary_drop, rows)):
            return None
    if temporary_arm is not None:
        # The drop of an arm-local temporary has no single reaching
        # definition after a join. Require both the origin and its
        # physical axis on this particular set of citations.
        if (related or rows or None in via or any(x is not None for x in
                (numbered, signature, parameter_drop, loop_operand, capture, unbound,
                 static_note, temporary_drop, capture_arm, nested_parent))):
            return None
        from rv3_link_o_tempflags import placed
        if not placed(b, indices, citations, inputs, temporary_arm):
            return None
    if temporary_chain is not None:
        # A suffix of a let chain can create a second unnamed guard
        # of the same type on the first guard's row. Check the complete
        # ordered proof again, including the other guard's location.
        if (related or rows or None in via or any(x is not None for x in
                (numbered, signature, parameter_drop, loop_operand, capture, unbound,
                 static_note, temporary_drop, capture_arm, nested_parent, temporary_arm))):
            return None
        from rv3_link_o_chainguards import placed
        if not placed(b, indices, citations, inputs, temporary_chain):
            return None
    if parameter_drop is not None and (numbered is not None or signature is not None
            or len(indices) != 2 or len(citations) != 1 or parameter_drop not in inputs):
        return None
    direct = {local(b,n) for n in indices}
    others = {local(b,n) for n in inputs} | set(related)
    witnesses = []
    for num,*spans in citations:
        reading = b.by_target[num]
        m = reading.m
        here = [n for n in indices if written_row(b,n)==m.line]
        position = "instruction"
        if not here:
            here = [n for n in inputs if written_row(b,n)==m.line]
            position = "related instruction"
        if not here:
            position = (rows or {}).get(m.line)
            if not position:
                return None
        if signature is not None:
            # A mark on the first line of a function signature can
            # precede the first pattern as well as the opening brace.
            from rv3_link_parameter_patterns import signature as signature_slot
            if indices != (signature,) or not signature_slot(b, signature, m):
                return None
            witnesses.append(dict(position=position, source=here, connection="function signature",
                                  bindings=[(b.body, local(b, signature))]))
            continue
        if not any(owner==b.body and lo<=m.line<=hi for _,_,lo,hi,owner in b.d.hir["body"]):
            # The initializer can start on the next line. Only its
            # own static declaration can have a receipt above it.
            static = b.d.static_decls.get(b.body)
            declaration = (static and static==m.binding and m.role=="dot" and
                           m.line==static.line and any(local(b,j)==0 and
                           b.events[j]["k"] in ("Assignment","CallResult") for j in indices))
            # In a multiline signature the argument can precede the
            # first brace by more than one line.
            if not declaration and not (m.binding and m.binding.body==b.body and m.binding.line==m.line and
                    any(b.events[n]["k"]=="Parameter" and m.binding.local==local(b,n)
                        for n in indices)):
                return None
        if returned_capture is not None:
            # Check the whole receipt on the environment field. Only
            # its opening clause uses the ordinary inner-body prefix.
            from rv3_link_closure_returns import placed
            if not placed(b, indices, citations[0], tuple(inputs), returned_capture):
                return None
            witnesses.append(dict(position=position, source=here, connection="captured binding in closure body",
                                  bindings=[(returned_capture.body, returned_capture.local)]))
            continue
        if capture_arm is not None:
            # A longer heading on a captured dot must identify both
            # the closure and the exact arm. Recheck the whole proof
            # including the captured Boolean and the destination.
            from rv3_link_capture_arms import placed
            if not placed(b, indices, citations[0], tuple(inputs), capture_arm):
                return None
            witnesses.append(dict(position=position, source=here, connection="captured binding in closure body",
                                  bindings=[(capture_arm.body, capture_arm.local)]))
            continue
        if temporary_inputs is not None:
            if not here:
                return None
            witnesses.append(dict(position=position, source=here, connection="paired temporary arguments",
                                  bindings=[(b.body, local(b, temporary_inputs))]))
            continue
        if temporary_chain is not None:
            witnesses.append(dict(position=position, source=here, connection="guard in a tested let chain",
                                  bindings=[(b.body, local(b, temporary_chain))]))
            continue
        if temporary_arm is not None:
            if not here:
                return None
            witnesses.append(dict(position=position, source=here, connection="temporary in a verified arm",
                                  bindings=[(b.body, local(b, temporary_arm))]))
            continue
        if temporary_drop is not None:
            # Keep the two sources distinct even if a failure exits
            # on the very line that received the temporary.
            if num == citations[0][0]:
                position, here = "related instruction", [temporary_drop]
            elif m.line != written_row(b, indices[0]):
                position, here = rows[m.line], []
            witnesses.append(dict(position=position, source=here, connection="temporary with verified receipt",
                                  bindings=[(b.body, local(b, temporary_drop))]))
            continue
        if parameter_drop is not None:
            # A numbered parameter can also have a closing Drop on
            # that axis. Check both the real entry and this dot.
            from rv3_destruction import single_runtime
            from rv3_link_numbered import attached, entries, pattern
            arg = parameter_drop
            if (m.role != "dot" or not (slot := pattern(b, arg))
                    or not (handle := attached(b, arg, m))
                    or {h for h, _ in entries(b, arg, slot)} != {handle}):
                return None
            site, run = indices
            place = b.events[arg]["place"]
            if (b.events[site]["k"] != "DropSite" or b.events[run]["k"] != "RuntimeDrop"
                    or any(b.events[j]["place"] != place or written_row(b, j) != m.line
                           or b.rows[j]["lane"] != "normal" for j in indices)
                    or single_runtime(b, site) != run):
                return None
            witnesses.append(dict(position=position, source=here, connection="numbered parameter drop",
                                  bindings=[(b.body, local(b, arg))]))
            continue
        if numbered is not None:
            # A numbered parameter lacks a name to attach to. Verify
            # the HIR slot and physical endpoint for every citation,
            # including the return of an unused caller reference.
            from rv3_link_numbered import attached
            if (numbered not in indices and numbered not in inputs
                    or len(indices) != 1 or direct != {local(b, numbered)}
                    or indices[0] != numbered and (b.events[indices[0]]["k"] != "CallerBoundary"
                                                  or not b.events[indices[0]].get("unused_entry"))
                    or not attached(b, numbered, m)):
                return None
            witnesses.append(dict(position=position, source=here, connection="numbered parameter",
                                  bindings=[(b.body, local(b, numbered))]))
            continue
        tags = []
        if m.role in ("fn","arrow"):
            for which,h in enumerate(m.endpoints):
                if h is None:
                    continue
                binding = b.binding(m,h)
                if loop_operand is not None and which == 0:
                    from rv3_link_item_calls import binding as item_binding
                    found = item_binding(b, loop_operand, m)
                    if (not found or binding and found != binding
                            or found != b.by_target[citations[0][0]].m.binding):
                        return None
                    binding = found
                if not binding:
                    other = b.d.chosen.get(h)
                    if not (which==0 and other and is_function(b,indices,m,other)):
                        return None
                    continue
                tags.append(binding)
        elif m.binding:
            tags.append(m.binding)
        slots = sorted({x.local for x in tags})
        bindings = {(x.body,x.local) for x in tags}
        if any(x.body!=b.body for x in tags):
            key = capture[num] if isinstance(capture, dict) else capture
            if nested_parent is None and not in_closure(b,reading,spans,key):
                # An explicit FnMut write can identify its own closure
                # without an "Inside" prefix. Require the complete
                # field proof again, including the direct parent.
                from rv3_link_capture_writes import placed
                if (isinstance(capture, dict) or not key or related or rows or None in via
                        or any(x is not None for x in (unbound, static_note, numbered, signature,
                               parameter_drop, loop_operand, temporary_drop, capture_arm))
                        or not placed(b, indices, citations, inputs, key)):
                    return None
            connection = "captured binding in closure body"
        elif not tags and m.role=="note" and static_note is not None:
            from rv3_static_access import address, note
            if (static_note not in indices or not note(b,m,static_note)
                    or not any((origin:=address(b,n)) and origin[0]==static_note for n in here)):
                return None
            # Record the address local in the *using* body. A note
            # supplies neither a caller binding nor a scope in the
            # initializer. The declaration link is the DefId at this
            # exact address definition, checked independently above.
            bindings.add((b.body,local(b,static_note)))
            connection = "static accessed in this body"
        elif not tags:
            expected=unbound.get(num) if isinstance(unbound,dict) else unbound
            if m.role not in ("fn","arrow") or not expected or m.role!=expected:
                return None
            connection = "function glyph" if m.role=="fn" else "return arrow"
        elif direct.intersection(slots):
            connection = "operand"
        elif others.intersection(slots):
            connection = "related binding"
        else:
            return None
        witnesses.append(dict(position=position,source=here,connection=connection,
                              bindings=sorted(bindings)))
    return dict(via=inputs,related=list(related),anchors=witnesses)


def separate(b):
    """Do not reuse identical evidence for separate operations of one kind.

    A reader can prove an entire chain in one conclusion. Two disjoint
    inferences about the same kind cannot both use the same wording and
    pointer positions, even when each works in isolation. This includes
    two arguments from identical calls. A derived conclusion (such as
    a completed aggregate) can depend on evidence for its inputs. That
    requires explicit input identities, recorded in its via list.
    """
    from collections import defaultdict
    conflicts = set()
    for style in (1,2):
        buckets = defaultdict(list)
        for k,(ix,refs,_) in enumerate(b.conclusions):
            words = frozenset((r[0],j) for r in refs for j in range(r[style][0],sum(r[style])))
            by_kind = defaultdict(set)
            for i in ix:
                if not b.rows[i]["rule"]:
                    by_kind[b.events[i]["k"]].add(i)
            for kind,rows in by_kind.items():
                earlier = buckets[words,kind]
                for other,old in earlier:
                    if (old==rows or old.issubset(b.placements[k]["via"])
                            or rows.issubset(b.placements[other]["via"])):
                        continue
                    conflicts.update((other,k))
                earlier.append((k,rows))
    if not conflicts:
        return
    keep = []
    where = []
    b.reasons.clear()
    for k,item in enumerate(b.conclusions):
        if k in conflicts:
            b.refused.append([item[0],item[1],"indistinguishable uses of "+item[2]])
            continue
        for i in item[0]:
            if not b.rows[i]["rule"]:
                b.reasons[i].append(len(keep))
        keep.append(item)
        where.append(b.placements[k])
    b.conclusions = keep
    b.placements = where
