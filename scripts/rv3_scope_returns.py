"""One storage end reached both during a let initializer and after binding."""
from rv3_contact import anchors, qualifier
from rv3_departures import routes
from rv3_inventory import loc
from rv3_observe import quote
from rv3_paths import written_row


def after_binding(b, key, departure):
    """Every path to this return has written the whole binding this lifetime."""
    _, stop, *_ = b.d.decls[key]
    if departure.span[0] < stop:
        return False
    writes = {tuple(e["at"]): e for e in b.d.events(key, ("Assignment", "CallResult"))
              if not e["place"]["projection"]}
    work = [departure.write]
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
        if hit:
            return True, hit
    return split, None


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
