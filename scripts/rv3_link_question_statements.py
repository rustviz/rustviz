"""A standalone question expression with an unused Copy output.

Recover the complete statement, both switch arms, the private success
copy and the actual residual return. Require the corresponding captions
on the question glyph and its call, or on both triggers of the closure.
No named store, extra use or inferred discard is a conclusion here.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued
from rv3_calls import call
from rv3_contact import on_site
from rv3_link_arguments import receipt
from rv3_link_callable_inputs import dispatch, receiver, subject
from rv3_link_nested import ordinary
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_success import count, forward, wording
from rv3_link_try import OPTION, RESULT, alternatives, extraction, operator, read_into
from rv3_link_try_inputs import exit_receipt, leaves
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_patterns import residual


def statement(b, c, arg, i):
    m = call(b, i)
    a, z = span = c.site["span"]
    line = c.site["line"]
    if (b.events[i]["k"] != "CallResult" or not m or m.result != i or not m.written
            or m.written[-2:] != (0, "call")
            or m.written[:4] != (a, z - 1, line, line) or m.written[6] != a
            or m.site["span"] != m.site["callsite"] or m.site["lowering"] or not path_to(b, i, arg)
            or b.events[i]["type"] != b.events[arg]["type"] or not b.events[arg]["copy_type"]
            or b.d.source[z - 1:z] != b"?" or b.body != b.owner
            or not only(h for h in b.d.hir["stmt"] if h[0] == a and h[2:] == (line, line)
                        and z < h[1] and b.d.source[z:h[1]].strip() == b";")
            or only(h for h in b.d.hir["question"] if h[4] == b.owner and h[2] <= line <= h[3])
            != (*span, line, line, b.owner)):
        return
    return m


def output(b, c, plus):
    step = forward(b, c, plus)
    if not step:
        return
    r, w = step
    q = b.events[w]
    l = q["place"]["local"]
    v = b.v[l]
    x, n = plus
    if (not b.scratch(l) or only(b.defs[l]) != w or b.users[l] or not v["copy_type"]
            or v["ref"] or v["needs_drop"] or v["source"] != b.site(w) or q["unsize_slice"]
            or q["successor"] or not b.site(w) == b.site(x) == b.site(n)
            or b.events[n]["k"] != "Copy" or b.events[n]["type"] != b.events[r]["type"]
            or b.events[r]["type"] != q["type"] or b.events[n]["move_out"]):
        return
    return [n, x, r, w]


def converted(b, c, plus, minus):
    """Do not assume the type or even the presence of a residual call."""
    i, n = minus
    e = b.events[n]
    incoming = b.events[c.args[1]]["type"]
    out = b.events[plus[1]]["type"]
    never = "std::convert::Infallible"
    if incoming == OPTION + out + ">":
        tag, value = "None", OPTION + never + ">"
    elif incoming == RESULT + out + ", ()>":
        tag, value = "Err", RESULT + never + ", ()>"
    else:
        return
    trail = residual(b, i, c, tag)
    if not trail or e["type"] != value or e["k"] != "Copy" or e["move_out"]:
        return
    _, r, w, sent, result = trail
    l = b.events[i]["place"]["local"]
    end = call(b, result)
    if (only(k for k in b.users[l] if b.events[k]["k"] in READS | LEND) != r
            or not path_to(b, i, r) or not path_to(b, w, sent) or sole(b, w) != sent
            or not read_into(b, w, r) or b.site(w) != b.site(n)
            or not b.events[sent]["move_out"] or not b.events[sent]["copy_type"]
            or not all(b.events[k]["type"] == value for k in (i, r, w, sent))
            or end.args != {1: sent} or end.site != c.site or end.block["arguments"] != [b.site(n)]
            or erased(b.events[result]["type"]) != b.v[0]["ty"]):
        return
    return [n, *trail]


def free(b, t, line, label):
    m = t.m
    if (m.role != "fn" or m.binding or m.column or m.endpoints != (None, None)
            or m.line != line or m.end != line or m.symbols != (label, "")):
        return False
    if label == "?":
        return m.handle is None
    # The written call under ? can be plain text. Reject a different
    # function's handle. No expression is located from a handle alone.
    tokens = b.d.tokens.get(m.handle)
    return tokens and all(b.d.source[x:y].decode() == label for x, y in tokens)


def standalone(b, c, m):
    line = c.site["line"]
    name = m.target()
    if (not ordinary(b, m) or m.args or m.block.get("method") or name != m.function
            or only(h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == line
                    and b.d.source[h[6]:h[7]].decode() == name) != m.written):
        return
    source = only(t for t in b.lines[line] if free(b, t, line, name))
    target = only(t for t in b.lines[line] if free(b, t, line, "?"))
    if not source or not target or source.m.lane != target.m.lane:
        return
    start = receipt(b, source, m.result, "[Tt]" + quote(f"he result of {name} goes to the ? operator."),
                    "[Tt]" + quote(f"ransfer of {name}’s result to the ? operator."))
    cue = agreement(source, start)
    if (cue is not None and cue != "On this path, " and check_path(b, c.args[1], source.m, cue)
            and on_site(b, m.result, source.m) and on_site(b, c.args[1], source.m)):
        yield source, target, start, []


def closure(b, c, m):
    if set(m.args) != {1, 2}:
        return
    j = m.args[1]
    a = b.definition(j)
    u = issued(b, a) if a is not None else None
    if u is None or sole(b, a) != j or not receiver(b, u, a):
        return
    use = dispatch(b, u, a, j, m)
    if not use or use[0] != "Fn" or b.events[u]["place"]["projection"]:
        return
    l = b.events[u]["place"]["local"]
    for t in b.participants[l]:
        mark = t.m
        name = subject(b, u, mark)
        # Before the ? test both closure triggers are on the
        # unsplit column. No enclosing choice can select this call.
        if (not name or name != m.target() or mark.lane or mark.role != "dot" or mark.line != mark.end
                or mark.endpoints != (mark.handle, None) or not on_site(b, u, mark)
                or not on_site(b, c.result, mark) or list(outcomes(b, b.events[u]["at"][0]))
                or any(h[4] == b.owner and h[0] <= m.written[0] < m.written[1] <= h[1]
                       for h in b.d.hir["leg"])
                or mark.symbols[0].partition("@")[0] != name or mark.symbols[1]):
            continue
        other = only(q for q in b.lines[mark.line] if q.m.role == "call" and q.m.handle == mark.handle)
        if (not other or other.words != t.words or other.m.binding != mark.binding
                or other.m.column != mark.column or other.m.symbols != mark.symbols
                or other.m.endpoints != mark.endpoints or other.m.end != mark.end or other.m.lane != mark.lane):
            continue
        start = receipt(b, t, u, quote(f"The call takes an immutable reference to the closure in {name}."),
                        quote(f"{name} borrowed for the call (immutable)."))
        end = only(n for n in b.kind["LoanEnd"] if edge_matches(b, u, n)
                   and b.events[n]["at"] == b.events[m.result]["at"]
                   and b.events[n]["successor"] == b.events[m.result]["successor"])
        if start and end is not None:
            yield t, other, start, [u, a, j, *use[1], end]


def question_statements(b):
    for j in b.kind["CallResult"]:
        if b.blocks[b.events[j]["at"][0]].get("lang") != "TryBranch" or not (data := operator(b, j)):
            continue
        c, arg, i = data
        m = statement(b, c, arg, i)
        if not m or not (arms := alternatives(b, c)):
            continue
        plus, minus, test = arms
        if not (normal := output(b, c, plus)) or not (exit_ids := converted(b, c, plus, minus)):
            continue
        proof = only(closure(b, c, m) if b.events[i].get("callable") else standalone(b, c, m))
        if not proof:
            continue
        src, dst, start, related = proof
        success = extraction(b, plus, dst)
        failed = exit_receipt(b, c, minus[1], src)
        cue = agreement(dst, success)
        number = count(b, plus[1], test[1])
        if cue == "After three ? operations succeed, ":
            if number != 3:
                continue
        elif cue == f"When {b.source(j)} on L{c.site['line']} succeeds, ":
            if (not number or not b.events[arg]["type"].startswith(OPTION)
                    or not b.v[0]["ty"].startswith(OPTION)):
                continue
            failed = receipt(b, src, minus[1], quote("? returns None to the caller."), quote("? returns None."))
            if agreement(src, failed) != cue.replace(" succeeds, ", " fails, "):
                continue
        elif not wording(b, plus[1], test[1], dst, success):
            continue
        edge = agreement(src, failed)
        if not edge:
            continue
        if cue == "When ? succeeds, ":
            if edge not in ("If the option is None, ", "If the result is Err, "):
                continue
        elif cue == "After two ? operations succeed, ":
            if edge != "When one ? succeeds and the next fails, ":
                continue
        elif cue == "After three ? operations succeed, ":
            if edge != "When two ? operations succeed and the next fails, ":
                continue
        elif not cue.endswith(" succeeds, ") or edge != cue[:-len(" succeeds, ")] + " fails, ":
            continue
        if (not all(on_site(b, n, dst.m) for n in normal)
                or not all(on_site(b, n, src.m) for n in exit_ids)
                or not leaves(b, c, exit_ids[-1], src.m)):
            continue
        hits = [start, success, failed]
        if related:
            name = m.target()
            end = receipt(b, src, m.result, quote(f"The immutable borrow of {name} ends when {name} returns."),
                          quote(f"The immutable borrow of {name} ends on return from {name}."))
            if not end or agreement(src, end) != agreement(src, start):
                continue
            hits.extend([(src.target, *success[1:]), (dst.target, *failed[1:]), (dst.target, *start[1:]),
                         end, (dst.target, *end[1:])])
        elif any(sum(a) != z[0] for a, z in zip(start[1:], failed[1:], strict=True)):
            continue
        # Only the success clause describes a copy. On failure the
        # private copies prove which conversion returns None or Err.
        claimed = [n for n in [*normal, exit_ids[-1]] if not b.rows[n]["rule"] and not b.reasons[n]]
        if claimed:
            b.record(claimed, hits, "standalone question copies its success value or returns early",
                     via=[i, arg, j, *test, *related, *(n for n in [*normal, *exit_ids] if n not in claimed)],
                     unbound="fn")
