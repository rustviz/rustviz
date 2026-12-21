"""An explicit argument to ? and the two possible results of that operation.

The operation has a single HIR extent. Its argument, each projection
of the ControlFlow result and the residual call need their own reaching
definitions. Keep the three effects on independently tested sentences.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, on_site, qualifier, ref_kind, resolved_use
from rv3_departures import routes
from rv3_link_branch_ends import decision
from rv3_link_initializers import destination
from rv3_link_payloads import agreement
from rv3_observe import READS, only, quote
from rv3_paths import check_path, lowered
from rv3_patterns import record_residual, residual
from rv3_transfers import consequence, noncopy, payload, using

QUESTION = "Desugaring(QuestionMark)"
OPTION = "std::option::Option<"
RESULT = "std::result::Result<"
FLOW = "std::ops::ControlFlow<"


def read_into(b, i, n):
    """Check the whole store and the read, including its Copy semantics."""
    w, e = b.events[i], b.events[n]
    p = w["place"]
    v = b.v[p["local"]]
    if (w["k"] != "Assignment" or using(b, i) != n or p["projection"] or w["fields"]
            or erased(e["type"]) != v["ty"] or erased(w["type"]) != v["ty"]
            or e["copy_type"] != v["copy_type"]):
        return False
    return (e["k"] == "Copy" and not e["move_out"]) if v["copy_type"] else bool(noncopy(e))


def operator(b, j):
    c = call(b, j)
    if (not c or c.result != j or c.block.get("lang") != "TryBranch"
            or c.block["callee"] != "std::ops::Try::branch" or set(c.args) != {1}
            or len(c.block["arguments"]) != 1 or QUESTION not in c.site["lowering"]
            or c.site["macros"] or c.site["span"] != c.site["callsite"]):
        return
    a, z = c.site["span"]
    line = c.site["line"]
    if (a, z, line, line, b.owner) not in b.d.hir["question"]:
        return
    p = b.events[j]["place"]
    l = p["local"]
    arg = c.args[1]
    e = b.events[arg]
    maker = b.definition(arg)
    if (p["projection"] or not b.scratch(l) or only(b.defs[l]) != j
            or not b.v[l]["ty"].startswith(FLOW) or erased(b.events[j]["type"]) != b.v[l]["ty"]
            or e["k"] != "Move" or not e["move_out"] or e["fields"]
            or maker is None or sole(b, maker) != arg
            or b.site(maker) != c.block["arguments"][0] or b.site(maker)["macros"]
            or not a <= b.site(maker)["span"][0] < b.site(maker)["span"][1] < z
            or e["copy_type"] != b.v[e["place"]["local"]]["copy_type"]
            or erased(e["type"]) != b.v[e["place"]["local"]]["ty"]
            or erased(b.events[maker]["type"]) != erased(e["type"])):
        return
    return c, arg, maker


def alternatives(b, c):
    """Recover the two unary payloads of the exact switch on this result."""
    j = c.result
    l = b.events[j]["place"]["local"]
    arms = {}
    test = None
    for n in b.users[l]:
        if b.events[n]["k"] not in READS:
            continue
        e = b.events[n]
        parts = payload(b, n)
        if not parts or not b.reaches(j, n):
            return
        case, pos, v, field, rest = parts
        index = v["index"]
        checked = decision(b, *case[2:4])
        if (pos or rest or field or e["fields"] != ["0"] or v["arity"] != 1
                or (index, case[1]) not in ((0, "Continue"), (1, "Break")) or index in arms
                or not lowered(b, case, "QuestionMark") or not checked or checked[0] != case
                or not b.reaches(j, case[4]) or b.site(case[4])["span"] != c.site["span"]
                or test and test != checked[1]):
            return
        test = checked[1]
        i = only(i for i in b.peers(e["at"], "Assignment") if using(b, i) == n)
        if i is None or not read_into(b, i, n):
            return
        slot = b.events[i]["place"]["local"]
        pat = b.v[slot].get("pattern")
        a, z = c.site["span"]
        span = [z-1, z] if index else [a, z]
        if (only(b.defs[slot]) != i or not pat or QUESTION not in pat["lowering"]
                or pat["span"] != span or b.site(i)["span"] != span):
            return
        arms[index] = i, n
    if set(arms) != {0, 1}:
        return
    out, err = (erased(b.events[arms[k][1]]["type"]) for k in (0, 1))
    expected = FLOW + err + ("" if out == "()" else ", " + out) + ">"
    if expected == b.v[l]["ty"]:
        return arms[0], arms[1], test


def source(b, c, i, n):
    e = b.events[n]
    l = e["place"]["local"]
    site = b.site(n)
    span = site["span"]
    if (e["place"]["projection"] or e["fields"] or not b.root(l)
            or b.v[l]["guard_ref"] or not read_into(b, i, n)
            or erased(e["type"]) != b.v[l]["ty"] or e["copy_type"] != b.v[l]["copy_type"]
            or span != site["callsite"] or not resolved_use(b, l, span, True)):
        return
    # Two uses of the same operand on the same row need an ordinal
    # or other distinction. An unlabeled receipt cannot choose one.
    if any(k != c.result and b.site(k)["line"] == c.site["line"]
           and (other := operator(b, k)) and (x := using(b, other[2])) is not None
           and b.events[x]["place"] == e["place"] for k in b.kind["CallResult"]):
        return
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        if (m.endpoints != (m.handle, None) or m.line != m.end
                or not on_site(b, n, m) or not on_site(b, c.result, m)
                or not only(h for h in b.d.hir["use"] if h[4] == b.owner and list(h[:2]) == span
                            and h[5:7] == (key.start, key.stop) and h[-1] == key.name)):
            continue
        what = ("a copy of " if e["copy_type"] else "the value moved from ") + name
        hit = t.match("[Tt]he " + quote("? operator receives " + what + "."),
                      "[Pp]ass " + quote(what + " to the ? operator."), context=qualifier(b, n))
        prefix = agreement(t, hit)
        if prefix is None or prefix == "On this path, " and not m.lane:
            continue
        if e["copy_type"]:
            effect = t.match("[Tt]his copies the value in " + quote(name + "."),
                             "[Cc]opy from " + quote(name + "."), context=qualifier(b, n))
        else:
            effect = consequence(b, n, name, "the ? operator", m.line)
        if effect and effect[0] == t.target and agreement(t, effect) == prefix:
            yield t, [effect, hit]


def selected(at, hit):
    label = agreement(at, hit)
    return (label and "fails" not in label
            and ("? succeeds" in label or "two ? operations succeed" in label))


def extraction(b, arm, t):
    i, n = arm
    slot = b.events[i]["place"]["local"]
    copied = b.events[n]["copy_type"]
    kind = ref_kind(b.v[slot])
    context = qualifier(b, n, distinguish=True)

    hit = None
    if copied and kind != "mutable":
        term = "the immutable reference in " if kind else ""
        tail = quote(term + "the success value from ?.")
        hit = t.match("[Tt]his copies " + tail, "[Cc]opy from " + tail, context=context)
    elif noncopy(b.events[n]) and not kind:
        hit = t.match("[Tt]" + quote("he value extracted by ? moves, leaving its old location empty."),
                      ["[Mm]" + quote("ove from the success payload of ?."), quote("Old location empty.")],
                      context=context)
    return hit


def success(b, c, arm, t, refs, via):
    i, n = arm
    hit = extraction(b, arm, t)
    if selected(t, hit) and on_site(b, n, t.m):
        b.record([n, i], [*refs, hit], "success payload at the question operand", via=via)
    recipient(b, c, arm, refs, via)


def recipient(b, c, arm, refs, via, *, applies=selected):
    i, n = arm
    slot = b.events[i]["place"]["local"]
    copied = b.events[n]["copy_type"]
    kind = ref_kind(b.v[slot])
    r = only(k for k in b.users[slot] if b.events[k]["k"] in READS)
    if r is None or b.events[r]["place"] != b.events[i]["place"] or not b.reaches(i, r):
        return
    put = only(k for k in b.peers(b.events[r]["at"], "Assignment") if using(b, k) == r)
    if (put is None or not read_into(b, put, r) or b.events[r]["copy_type"] != copied
            or b.site(put)["span"] != c.site["span"]):
        return
    dst = b.events[put]["place"]["local"]
    pat = b.v[dst].get("pattern")
    if not pat or not b.root(dst) or kind != ref_kind(b.v[dst]):
        return
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and list(h[10:12]) == pat["span"] and list(h[:2]) == c.site["span"])
    if not decl:
        return
    if kind:
        what = "the " + kind + " reference " + ("copied" if copied else "moved")
    else:
        what = "a copy" if copied else "the value moved"
    for end, name in anchors(b, dst):
        if (not on_site(b, put, end.m) or not destination(b, dst, end, decl)
                or end.m.line != decl[9]):
            continue
        tail = what + " from the success payload of ?."
        received = end.match(quote(name + " now holds " + tail), quote(name + " gets " + tail),
                             context=qualifier(b, put, distinguish=True))
        if not applies(end, received):
            continue
        extra = []
        if not copied:
            moved = end.match("[Tt]" + quote("he value extracted by ? moves to " + name +
                                             ", leaving its old location empty."),
                              ["[Mm]" + quote("ove from the success payload of ? to " + name + "."),
                               quote("Old location empty.")], context=qualifier(b, put))
            if (agreement(end, moved) not in ("", agreement(end, received))
                    or any(a[0] + a[1] != z[0] for a, z in zip(received[1:], moved[1:], strict=True))):
                continue
            extra.append(moved)
        reason = "named recipient of question payload" if refs else "success of the question initializer"
        b.record([n, i, r, put], [*refs, received, *extra], reason, via=via)
        return


def failure(b, c, arm, t, refs, via):
    i, n = arm
    ty = b.events[c.args[1]]["type"]
    if ty.startswith(OPTION):
        tag, condition, value, head = "None", "If the option is None, ", "None", OPTION
    elif ty.startswith(RESULT):
        tag, condition, value, head = "Err", "If the result is Err, ", "an error", RESULT
    else:
        return
    path = residual(b, i, c, tag)
    if not path or not on_site(b, n, t.m):
        return
    _, r, put, read, ret = path
    end = call(b, ret)
    departure = routes(b.d, b.raw).sources.get(tuple(b.events[ret]["at"]))
    if (not read_into(b, put, r) or b.events[r]["copy_type"] != b.events[n]["copy_type"]
            or not erased(b.events[n]["type"]).startswith(head) or sole(b, put) != read
            or b.events[read]["k"] != "Move" or not b.events[read]["move_out"]
            or erased(b.events[read]["type"]) != erased(b.events[n]["type"])
            or b.events[read]["copy_type"] != b.events[n]["copy_type"]
            or set(end.args) != {1} or end.block["arguments"] != [b.site(n)]
            or not departure or not departure.residual or departure.line != t.m.line
            or departure.span != tuple(c.site["span"]) or end.site != c.site
            or not on_site(b, ret, t.m)
            or erased(b.events[ret]["type"]) != b.v[0]["ty"]):
        return

    def failed(m, seq, k, width):
        label = seq[k][0]
        return label == condition or (("? fails" in label or "next fails" in label or
                                       "another fails" in label or "? takes the early exit" in label)
                                      and check_path(b, n, m, label))

    exit_to = t.match(quote("? returns " + value + " to the caller."),
                      quote("? returns " + tag + "."), context=failed)
    if agreement(t, exit_to):
        record_residual(b, n, path, [*refs, exit_to], "early return from the named question operand", via)


def named_questions(b):
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch":
            continue
        data = operator(b, j)
        if not data:
            continue
        c, arg, i = data
        n = using(b, i)
        if n is None:
            continue
        arms = alternatives(b, c)
        if not arms:
            continue
        positive, negative, test = arms
        for t, refs in source(b, c, i, n):
            b.record([n, i, arg], refs, "named argument to question mark", via=[j])
            via = [n, i, arg, j, *test]
            success(b, c, positive, t, refs, via)
            failure(b, c, negative, t, refs, via)
            break
