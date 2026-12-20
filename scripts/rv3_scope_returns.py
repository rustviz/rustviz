"""One storage end reached both during a let initializer and after binding."""
from rv3_contact import anchors, qualifier
from rv3_departures import routes
from rv3_inventory import loc
from rv3_observe import quote
from rv3_paths import written_row


def consistent_paths(b):
    """Cross-check the execution graph used by the end-of-scope rules.

    rustc_events exports term.successors for borrow checking and
    execution_edges for normal reachability. FalseEdge and FalseUnwind
    only keep their first, real target in the latter. A checked list
    missing a real edge cannot attest to the origin of a storage end.
    """
    for block in b.blocks:
        if not block["real"] or block["cleanup"]:
            continue
        targets = block["targets"]
        checked = block.get("checked_targets")
        if not block.get("checked") or checked is None:
            return False
        if checked != targets and not (len(targets) == 1 and len(checked) == 2
                                       and targets == checked[:1]
                                       and "call_source" not in block and "otherwise" not in block):
            return False
    return True


def after_binding(b, key, departure):
    """Every path to this return has written the whole binding this lifetime."""
    _, stop, *_ = b.d.decls[key]
    return departure.span[0] >= stop and assigned_before(b, key, departure.write)


def assigned_before(b, key, point):
    """One successful whole write on every path in this lifetime."""
    writes = {tuple(e["at"]): e for e in b.d.events(key, ("Assignment", "CallResult"))
              if not e["place"]["projection"]}
    work = [tuple(point)]
    seen = set()
    proved = False
    while work:
        q = block, index = work.pop()
        if q in seen:
            continue
        seen.add(q)
        prev = [(block, index-1)] if index else b.pred.get(q)
        if not prev:
            return False
        for p in prev:
            if b.sites[loc(p)].get("ends_slot") == key.local:
                return False
            if p in writes:
                op = writes[p]
                if op["k"] == "CallResult" and op["successor"] != list(q):
                    return False
                proved = True
            else:
                work.append(p)
    return proved


def heading(b, group, second):
    rows = sorted({k for k, v in b.d.physical.items() if v in {d.line for d in group}})
    if {b.d.physical[r] for r in rows} != {d.line for d in group} or len(rows) != len({d.line for d in group}):
        return
    nums = [f"L{r}" for r in rows]
    lines = " or ".join(nums) if len(nums) <= 2 else ", ".join(nums[:-1]) + ", or " + nums[-1]
    if all(d.residual for d in group):
        return f"When ? returns early on {lines}, "
    if second:
        return f"On return at {lines}, "
    if any(d.residual for d in group):
        return f"On early return at {lines}, "
    return f"On the return at {lines}, "


def split_end(b, i, exits):
    """Never use a single 'goes out of scope' as proof for both arrivals."""
    # The braces reader also calls this directly. Do not let a
    # failed path certificate fall through to the ordinary wording.
    if not consistent_paths(b):
        return True, None
    l = b.events[i]["place"]["local"]
    rt = routes(b.d, b.raw)
    split = False
    for t, name in anchors(b, l):
        m = t.m
        # Never fall back to reusing the second sentence for every
        # incoming return if the first one loses its compiler witness.
        if any("Rust hasn’t bound " in text or "Rust skips binding " in text for text in m.words):
            split = True
        key = m.binding
        if not key or key not in b.d.decls or key.body != b.body or key.local != l:
            continue
        before = {k for k in exits if b.d.before_binding(key, k.write)}
        after = exits - before
        if not before or not after:
            continue
        split = True
        if (m.line != written_row(b, i) and any(m.line != k.line for k in exits)
                or not all(rt.lane(m, k.span) for k in exits)
                or not all(after_binding(b, key, k) for k in after)):
            continue

        def qualifies(mark, words, j, group, second=False):
            return (words[j][0] == heading(b, group, second)
                    and all(qualifier(b, i, k, distinguish=True)(mark, words, j, 1) for k in group))

        def context(mark, words, j, size):
            return (qualifies(mark, words, j, before)
                    and qualifies(mark, words, j+1, after, True))

        def combined(mark, words, j, size):
            return qualifies(mark, words, j, exits) and not words[j+1][0]

        subject = quote(name)
        no = r"Rust hasn’t bound " + subject + r" yet\."
        hit = None
        if not {k.line for k in before} & {k.line for k in after}:
            hit = t.match([no, subject + r" (?:goes out of scope|leaves scope)\."],
                          [no, subject + r" leaves scope\."], context=context)
        if not hit:
            same = [r"Rust skips binding " + subject + r" if it’s still evaluating "
                    + subject + r"’s initializer\.", "Otherwise " + subject + r" leaves scope\."]
            hit = t.match(same, same, context=combined)
        if not hit:
            # These two sentences give the condition in terms of the
            # binding stage. Both groups still require the same compiler
            # paths, initializer and successful writes as numbered exits.
            if all(k.residual for k in exits):
                stages = [quote(f"Rust skips binding {name} if ? returns early during {name}’s initializer."),
                          quote(f"Once bound, {name} leaves scope when ? returns early.")]
            else:
                stages = [quote(f"Rust skips binding {name} if a return interrupts {name}’s initializer."),
                          quote(f"Once bound, {name} leaves scope on return.")]

            def by_stage(mark, words, j, size):
                return (not words[j][0] and qualifier(b, i)(mark, words, j, size))

            hit = t.match(stages, stages, context=by_stage)
        if hit:
            return True, hit
    return split, None


def unresolved_split(b, i):
    """Do not reuse ordinary words for a partly unbound storage end.

    Even if all the HIR departure spans are lost, the regular end and
    a separate failed initializer have different incoming assignments.
    An ordinary end beside a split notice still needs its own write.
    """
    e = b.events[i]
    for t, name in anchors(b, e["place"]["local"]):
        if any(f"Rust hasn’t bound {name} yet." in w or f"Rust skips binding {name} if " in w
               or f"Rust skips binding {name}." in w
               for w in t.m.words):
            return not assigned_before(b, t.m.binding, e["at"])
    return False


def mixed_ends(b, i, exits):
    split, hit = split_end(b, i, exits)
    if hit:
        b.record([i], [hit], "returns before and after binding",
                 rows={k.line: "return ending storage" for k in exits})
    return split


def closure_ends(b, i):
    """A closure has its own MIR body and shares the outer HIR owner.

    Resolve only exact, written question-mark spans of this closure's
    own FromResidual results. Use a private route table for this rule.
    Other scopes and departures keep their original requirements.
    """
    from copy import copy
    from rv3_departures import Routes

    if b.raw["kind"] != "Closure" or b.owner == b.body:
        return False
    # Body.owner follows AggregateKind::Closure DefIds. Each recovered
    # question must also lie in this closure's HIR body, with no macro.
    bounds = [q[:2] for q in b.d.hir["body"] if q[4] == b.body]
    if len(bounds) != 1:
        return False
    start, stop = bounds[0]
    calls = set()
    for op in b.raw["events"]:
        if (op["k"] == "CallResult" and op["place"] == dict(local=0, projection=[])
                and b.raw["blocks"][op["at"][0]].get("lang") == "FromResidual"):
            site = b.sites[loc(op["at"])]
            a, z = site["callsite"]
            if (not site["macros"] and site["span"] == [a, z] and start <= a < z <= stop
                    and site["lowering"] == ["Desugaring(QuestionMark)"]):
                calls.add((a, z))
    if len(calls) < 2:
        return False
    questions = [(*q[:4], b.body) for q in b.d.hir["question"]
                 if q[4] == b.owner and q[:2] in calls]
    if len(questions) != len(calls) or {q[:2] for q in questions} != calls:
        return False
    drawing = copy(b.d)
    drawing.hir = dict(b.d.hir, question=questions)
    exits = Routes(drawing, b.raw).origins(b.events[i]["at"])
    if (len(exits) > 1 and None not in exits
            and all(k.residual and k.span == tuple(b.sites[loc(k.write)]["callsite"]) for k in exits)):
        return mixed_ends(b, i, exits)
    return False


def interrupted(b, i, exits):
    """A return during the initializer, displayed at the closing brace.

    StorageDead after a bare declaration is insufficient. Require a
    single initializer for this pattern and a complete set of writes
    to the return place inside it, before any binding write.
    """
    if not exits or None in exits:
        return False
    l = b.events[i]["place"]["local"]
    pat = b.v[l].get("pattern")
    if not pat or pat["macros"] or pat["span"] != pat["callsite"]:
        return False
    rt = routes(b.d, b.raw)
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (not key or key.body != b.body or key.local != l or key not in b.d.decls
                or not any(f"Rust skips binding {name}." in text for text in m.words)
                or any(m.line == k.line for k in exits)):
            continue
        inits = [q for q in b.d.hir["initializer"] if q[4] == b.owner
                 and q[6:10] == b.d.decls[key] and list(q[10:12]) == pat["span"]]
        if len(inits) != 1:
            continue
        # The notice can be on the end of storage or exactly where
        # this declaration would produce the binding on success.
        init = inits[0]
        if m.line != written_row(b, i) and m.line != init[3]:
            continue
        if m.line == init[3] and init[3] != init[9]:
            continue
        a, z = init[:2]
        if not all(a <= k.span[0] < k.span[1] <= z and rt.lane(m, k.span)
                   and b.d.before_binding(key, k.write) for k in exits):
            continue

        def checked(mark, seq, j, size):
            return all(qualifier(b, i, k, distinguish=True)(mark, seq, j, size) for k in exits)

        def headed(mark, seq, j, size):
            prefix = seq[j][0]
            if prefix != heading(b, exits, False):
                from rv3_question_paths import early
                if len(exits) != 1 or not early.fullmatch(prefix):
                    return False
            return checked(mark, seq, j, size)

        tail = " without initializing " + quote(name) + r"\."
        skipped = quote(f"Rust skips binding {name}.")
        hit = t.match(["[Ee]xecution leaves this scope"+tail, skipped],
                      ["[Ss]cope ends"+tail, skipped], context=headed)
        if not hit and len(exits) == 1:
            departure, = exits
            labels = [r for r, value in b.d.physical.items() if value == departure.line]
            if len(labels) == 1 and not departure.residual:
                suffix = f" at L{labels[0]}" + tail
                hit = t.match(["[Ee]xecution returns"+suffix, skipped],
                              ["[Rr]eturn"+suffix, skipped], context=checked)
        if hit:
            rows = {k.line: "return ending storage" for k in exits}
            if m.line != written_row(b, i):
                rows[init[3]] = "completion of exact HIR initializer"
            b.record([i], [hit], "return during initialization, before binding", rows=rows)
            return True
    return False


def never_assigned(b, key, end):
    """No initialization or partial write on a path into this end."""
    writes = {tuple(b.events[i]["at"]) for i in b.defs[key.local]}
    if not writes:
        return False
    pending = [tuple(end)]
    seen = set()
    entry = False
    while pending:
        point = k, j = pending.pop()
        if point in seen:
            continue
        seen.add(point)
        if point == (0, 0):
            entry = True
            continue
        prev = [(k, j - 1)] if j else b.pred.get(point)
        if not prev:
            return False
        for v in prev:
            if v in writes or b.sites[loc(v)].get("ends_slot") == key.local:
                return False
            pending.append(v)
    return entry


def declared(b, i, exits, siblings):
    """A bare declaration precedes an explicit return without assignment.

    Validate the return and a complementary initialized end separately.
    Nothing is presumed about the drop flag or the value at scope end.
    """
    from rv3_paths import check_path
    from rv3_observe import only, WRITERS
    e = b.events[i]
    l = e["place"]["local"]
    pat = b.v[l].get("pattern")
    if (not pat or pat["macros"] or pat["lowering"] or pat["span"] != pat["callsite"]
            or not b.v[l]["user"] or b.v[l]["arg"] or len(exits) != 1):
        return False
    candidates = [(t, name) for t, name in anchors(b, l)
                  if all(name + " was in scope but unreadable." in words for words in t.m.words)]
    if not candidates:
        return False
    stmt = only(x for x in b.d.hir["let"] if list(x[4:6]) == pat["span"])
    if (not stmt or any(x[4] == b.owner and list(x[10:12]) == pat["span"]
                        for x in b.d.hir["initializer"])):
        return False
    exit, = exits
    rt = routes(b.d, b.raw)
    here = written_row(b, i)
    for t, name in candidates:
        key = t.m.binding
        if (not key or key.body != b.body or key.local != l or key.name != name
                or b.d.decls.get(key) != stmt[:4] or t.m.line != here or t.m.end != here
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not rt.lane(t.m, exit.span if exit else None)):
            continue
        subject = quote(name)
        if not exit:
            # Exactly one exit of each kind, so the initialized one
            # cannot stand for two different StorageDead occurrences.
            peers = [j for j in siblings if j != i]
            if len(peers) != 1 or not assigned_before(b, key, e["at"]):
                continue
            other = b.events[peers[0]]
            leaves = rt.origins(other["at"])
            if (not leaves or None in leaves or written_row(b, peers[0]) != here
                    or not never_assigned(b, key, other["at"])):
                continue
            hit = t.match(subject + r" goes out of scope\.", subject + r" leaves scope\.",
                          context=lambda m, s, j, k: s[j][0] == "After initialization, "
                          and check_path(b, i, m, ""))
            if hit:
                b.record([i], [hit], "end after assignment on every arrival")
                return True
            continue
        if (exit.residual or not stmt[1] <= exit.span[0] < exit.span[1]
                or not never_assigned(b, key, e["at"])):
            continue
        row = only(x for x, y in b.d.physical.items() if y == exit.line)
        result = only(b.peers(exit.write, WRITERS, dict(local=0, projection=[])))
        if (not row or result is None or b.site(result)["macros"]
                or not only(x for x in b.d.hir["leave"] if x[4] == b.owner and x[:2] == exit.span)):
            continue
        # Pass the independently checked return line to the ordinary
        # path reader, so a nested match refers to the arm of this exit.
        def checked(mark, seq, j, size):
            header = seq[j][0]
            return (header and not any(p for p, _ in seq[j+1:j+size])
                    and check_path(b, i, mark, f"On return at L{row}, " + header, exit))

        tail = f" at L{row} without initializing " + subject + r"\."
        state = subject + r" was in scope but unreadable\."
        hit = t.match(["[Ee]xecution returns" + tail, state],
                      ["[Rr]eturn" + tail, state], context=checked)
        if hit:
            b.record([i], [hit], "return after declaration, before assignment",
                     rows={exit.line: "return ending storage"})
            return True
    return False
