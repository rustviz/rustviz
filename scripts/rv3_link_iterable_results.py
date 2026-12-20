"""A written call supplies the iterable or an input to its adapter.

Check the complete for expression, rustc's IntoIterator call, the
iterator slot and Iterator::next, independently of the outer function
glyph. The glyph can be attached to the other argument of a method.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, on_site, resolved_use
from rv3_link_arguments import receipt
from rv3_link_iterators import issuance
from rv3_link_nested import endpoint, ordinary
from rv3_link_patterns import path_to
from rv3_observe import only, quote
from rv3_paths import check_path
from rv3_transfers import noncopy, using


def supplier(b, c, pos):
    j = c.args.get(pos)
    if j is None or not noncopy(b.events[j]) or b.site(j) != c.site or b.events[j]["fields"]:
        return
    n = b.definition(j)
    if n is None or b.events[n]["k"] != "CallResult" or not path_to(b, n, j) or sole(b, n) != j:
        return
    source = call(b, n)
    r = b.events[j]
    v = b.v[r["place"]["local"]]
    if (not ordinary(b, source) or source.result != n or source.site["lowering"]
            or source.site != c.block["arguments"][pos - 1] or source.site != v["source"]
            or v["copy_type"] or erased(r["type"]) != v["ty"] or r["type"] != b.events[n]["type"]):
        return
    if source.written[-1] == "method" and not source.block.get("method"):
        return
    for k, actual in enumerate(source.block["arguments"]):
        arg = source.argument(k)
        if (not arg or actual["macros"] or list(arg[:2]) != actual["span"]
                or not source.written[0] <= arg[0] < arg[1] <= source.written[1]):
            return
    return source


def loop(b, i):
    c = call(b, i)
    if (not c or c.result != i or c.block.get("lang") != "IntoIterator"
            or c.block["callee"] != "std::iter::IntoIterator::into_iter"
            or c.block.get("call_source") != "Normal" or c.site["macros"] or set(c.args) != {1}
            or len(c.block["arguments"]) != 1 or c.site["lowering"] != ["Desugaring(ForLoop)"]):
        return
    expr = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and list(h[:2]) == c.site["callsite"])
    src = supplier(b, c, 1)
    if (not expr or not src or src.site["span"] != c.site["span"]
            or not expr[0] < src.written[0] < src.written[1] < expr[1]):
        return
    via = iterator_use(b, c)
    if via:
        return src, c.args[1], via


def iterator_use(b, c, *, local_type=erased):
    """Trace a proven implicit IntoIterator result to this loop's next receiver."""
    i = c.result
    sent = sole(b, i)
    if sent is None or not noncopy(b.events[sent]) or b.events[sent]["type"] != b.events[i]["type"]:
        return
    w = only(b.peers(b.events[sent]["at"], "Assignment"))
    if w is None or using(b, w) != sent or not b.site(w) == b.site(sent) == c.site:
        return
    dest = b.events[w]["place"]
    l = dest["local"]
    if (dest["projection"] or only(b.defs[l]) != w or b.v[l]["source"]["callsite"] != c.site["callsite"]
            or erased(b.events[w]["type"]) != erased(b.events[i]["type"])
            or local_type(b.events[w]["type"]) != b.v[l]["ty"]):
        return
    nxt = only(k for k in b.kind["CallResult"] if b.blocks[b.events[k]["at"][0]].get("lang") == "IteratorNext"
               and b.site(k)["callsite"] == c.site["callsite"])
    test = call(b, nxt) if nxt is not None else None
    if (not test or test.block["callee"] != "std::iter::Iterator::next" or set(test.args) != {1}
            or test.site["lowering"] != c.site["lowering"] or test.site["macros"]):
        return
    borrow = only(n for n in b.users[l] if b.events[n]["k"] == "Borrow" and b.events[n]["place"] == dest)
    if borrow is None or (ref := issuance(b, borrow)) is None:
        return
    inner = dict(local=b.events[ref]["place"]["local"], projection=["deref"])
    res = only(n for n in b.kind["Reservation"] if b.events[n]["place"] == inner)
    arg = test.args[1]
    if (res is None or (receiver := issuance(b, res)) is None or not b.reaches(ref, res)
            or b.definition(arg) != receiver or not noncopy(b.events[arg])
            or not only(q for q in b.raw["loans"] if q["loan"] == b.events[res]["loan"]
                        and q.get("activate") == b.events[nxt]["at"])):
        return
    via = [i, sent, w, borrow, ref, res, receiver, arg, nxt]
    if all(b.site(n)["callsite"] == c.site["callsite"] and b.site(n)["lowering"] == c.site["lowering"]
           and not b.site(n)["macros"] for n in via):
        return via


def attached(b, c, t):
    """Prove the named input on the arrow attached to the function."""
    m = t.m
    h, end = m.endpoints
    key = b.binding(m, h)
    if (not key or end or c.target() != c.function or m.symbols[1] != c.function
            or column(b, key.local, m, 0) != m.symbols[0].partition("@")[0]):
        return
    if c.written[-1] == "method" and c.block.get("method"):
        if c.block["callee"] in ("std::iter::Iterator::zip", "std::iter::Iterator::chain"):
            pos = 2
        elif c.block["callee"] == "std::iter::IntoIterator::into_iter":
            pos = 1
        else:
            return
    elif c.written[-1] == "call" and not c.block.get("method") and c.written_position(1) == (1, 1):
        pos = 1
    else:
        return
    if set(c.args) != set(range(1, pos + 1)) or c.written[-2] != pos:
        return
    j = c.args[pos]
    a = b.definition(j)
    arg = c.argument(pos - 1)
    if (not arg or a is None or sole(b, a) != j or not path_to(b, a, j) or b.site(j) != c.site
            or b.events[j]["k"] != "Move" or not b.events[j]["move_out"]
            or c.block["arguments"][pos - 1] != b.site(a) or list(arg[:2]) != b.site(a)["span"]
            or b.events[j]["type"] != b.events[a]["type"]):
        return
    r = using(b, a)
    if r is None or b.site(r) != b.site(a) or not resolved_use(b, key.local, list(arg[:2]), True):
        return
    e = b.events[r]
    v = b.v[key.local]
    if (e["fields"] or e["place"] != dict(local=key.local, projection=[]) or not on_site(b, r, m)
            or not erased(e["type"]) == v["ty"] == erased(b.events[j]["type"])
            or not (noncopy(e) or e["k"] == "Copy" and e["copy_type"])
            or not e["copy_type"] == v["copy_type"] == b.events[j]["copy_type"]):
        return
    arrow = only(u for u in b.lines[m.line] if u.m.role == "arrow" and u.m.symbols == m.symbols
                 and u.m.endpoints == m.endpoints and u.m.lane == m.lane and u.m.end == m.end)
    if not arrow or b.binding(arrow.m, h) != key:
        return
    name = b.d.columns[h]
    noun = ""
    if v["ref"]:
        noun = "the immutable reference in " if v["immutable_ref"] else "the mutable reference in "
    verb = "[Mm]ove" if noncopy(e) else "[Cc]opy"
    tail = name + " to " + c.function + "."
    hit = receipt(b, arrow, r, verb + quote(" from " + noun + tail), verb + quote(" from " + tail))
    if hit:
        return [r, a, j], [hit]


def phrase(b, c, t, j):
    """Identify the outer call token and check its exact use by for."""
    m = t.m
    if (m.role != "fn" or m.line != m.end or m.binding or m.column or not on_site(b, c.result, m)
            or not on_site(b, j, m) or m.line != c.written[8] or c.function not in c.names()):
        return
    tokens = b.d.tokens.get(m.handle, ())
    if only(h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == m.line
            and h[6:8] in tokens) != c.written:
        return
    name = c.function
    via, hits = [], []
    if any(m.endpoints):
        proof = attached(b, c, t)
        if not proof:
            return
        via, hits = proof
        hit = receipt(b, t, c.result, "[Tt]" + quote("he result of " + name + " moves to the for loop."),
                      "[Mm]" + quote("ove from " + name + "’s result to the for loop."))
    elif endpoint(b, c, m) == [c.result]:
        hit = receipt(b, t, c.result, "[Tt]" + quote("he iterable receives the result of " + name + "."),
                      "[Pp]" + quote("ass the result of " + name + " to the iterable."))
        if not hit and c.block["callee"] == "std::iter::zip":
            hit = receipt(b, t, c.result, "[Tt]" + quote("he result of zip moves to the for loop."),
                          "[Mm]" + quote("ove from zip’s result to the for loop."))
    else:
        return
    if not hit:
        return
    cue = t.words[0][hit[1][0]][0]
    if (cue == "On this path, " or not check_path(b, j, m, cue)
            or any(b.by_target[h[0]].words[0][h[1][0]][0] != cue for h in hits)):
        return
    return via, [*hits, hit], cue


def adapter(b, c, t, cue, last):
    if c.function not in ("zip", "chain"):
        return [], []
    if c.block["callee"] == "std::iter::zip" and c.written[-1] == "call" and not c.block.get("method"):
        order = [1, 2]
    elif (c.written[-1] == "method" and c.block.get("method")
          and c.block["callee"] == "std::iter::Iterator::" + c.function and t.m.endpoints[0]):
        order = [1]
    else:
        return
    ids, hits = [], []
    for pos in order:
        inner = supplier(b, c, pos)
        arg = c.argument(pos - 1)
        if (not inner or not arg or arg[:2] != inner.written[:2] or inner.target() != inner.function
                or not on_site(b, inner.result, t.m) or not check_path(b, c.args[pos], t.m, cue)
                or len(order) == 2 and c.written_position(pos) != (pos, 2)):
            return
        goal = f"argument {pos} of zip" if len(order) == 2 else c.function
        fn = inner.function
        hit = receipt(b, t, inner.result, "[Tt]" + quote(f"he result of {fn} moves to {goal}."),
                      "[Mm]" + quote(f"ove from {fn}’s result to {goal}."))
        if not hit or t.words[0][hit[1][0]][0] != cue:
            return
        ids.extend([inner.result, c.args[pos]])
        hits.append(hit)
    for style in (1, 2):
        if [h[style][0] for h in [*hits, last]] != list(range(len(hits) + 1)):
            return
    return ids, hits


def iterable_results(b):
    for i in b.kind["CallResult"]:
        if b.blocks[b.events[i]["at"][0]].get("lang") != "IntoIterator" or not (data := loop(b, i)):
            continue
        c, j, steps = data
        for t in b.lines[c.written[8]]:
            proof = phrase(b, c, t, j)
            if not proof:
                continue
            via, hits, cue = proof
            parts = adapter(b, c, t, cue, hits[-1])
            if not parts:
                continue
            ids, refs = parts
            # The free function has an independent receipt for zip's
            # own result. Here we prove the two numbered arguments.
            if c.block["callee"] == "std::iter::zip":
                via.extend((c.result, j))
                reason = "numbered results supply the zip iterable"
            else:
                ids.extend((c.result, j))
                reason = "iterator adapter and its receiver supply for" if refs else "written call supplies the iterable"
            fresh = [n for n in ids if not b.rows[n]["rule"] and not b.reasons[n]]
            if fresh:
                b.record(fresh, [*refs, *hits], reason, via=[*steps, *via, *(n for n in ids if n not in fresh)],
                         unbound="fn")
            break
