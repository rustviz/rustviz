"""A borrow of the input may outlive the method using it."""
from rv3_arguments import sole
from rv3_assertions import condition
from rv3_borrows import edge_matches, issued, issue_store, macro_call
from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_cut_inputs import argument, end, maker_of, ref, written
from rv3_cut_results import visible
from rv3_cut_text import link, phrase
from rv3_link_arguments import temporary
from rv3_link_call_ends import continuous
from rv3_observe import only
from rv3_paths import outcomes, written_row


def assertion(b, i, j, first):
    n = end(b, i)
    c = first
    u = sole(b, c.result, {"Borrow"})
    if n is None or u is None:
        return
    mac = macro_call(b, n)
    if (not mac or mac[1] not in ("assert_eq", "assert_ne") or macro_call(b, u) != mac
            or not mac[2][0] <= c.site["span"][0] < c.site["span"][1] <= mac[2][1]
            or b.definition(u) != c.result or b.events[u]["kind"] != "Shared"
            or b.events[u]["place"] != b.events[c.result]["place"] or not b.reaches(u, n)
            or condition(b, n, mac) != "both"
            or not written(b, c, 1, "method", b.site(j)["span"])):
        return
    message = f"Rust borrows this temporary immutably until {mac[1]}! succeeds."
    return (n,), message, [u]


def deref(b, callsite):
    j = callsite.result
    r = sole(b, j, {"Borrow"})
    l = b.events[j]["place"]["local"]
    if (r is None or b.events[r]["kind"] != "Shared" or b.events[r]["at"] != b.events[j]["successor"]
            or b.events[r]["place"] != dict(local=l, projection=["deref"]) or only(b.defs[l]) != j
            or callsite.block.get("call_source") != "OverloadedOperator" or not b.v[l]["ref"]):
        return
    a = issue_store(b, r)
    if a is None or issued(b, a) != r or not b.scratch(b.events[a]["place"]["local"]):
        return
    move = sole(b, a, {"Move"})
    arg = move is not None and argument(b, a, move)
    if (not arg or arg[1] != 1 or len(arg[0].args) != 1 or arg[0].written != callsite.written
            or arg[0].site != callsite.site):
        return
    return arg[0], [r, a, move, arg[0].result]


def guard_copy(b, i, j, first):
    q = b.events[i]
    if not b.v[q["place"]["local"]]["ty"].startswith("std::cell::Ref<'_, "):
        return
    c = first
    via = []
    while b.events[c.result]["callee"] == "std::ops::Deref::deref":
        follow = deref(b, c)
        if not follow or len(via) > 4:
            return
        c, path = follow
        via.extend(path)
    if not via or not written(b, c, 1, "method", b.site(j)["span"]):
        return
    result = b.events[c.result]
    l = result["place"]["local"]
    tight = b.v[l]["ty"]
    read = sole(b, c.result, {"Copy"})
    if (not tight.startswith("std::option::Option<&") or result["place"]["projection"]
            or only(b.defs[l]) != c.result or read is None):
        return
    load = b.events[read]
    if (load["op"] != "Use" or not load["copy_type"]
            or load["place"] != dict(local=l, projection=[dict(downcast=1), dict(field=0), "deref"])):
        return
    ends = [n for n in b.kind["LoanEnd"] if b.events[n]["loan"] == q["loan"]]
    if len(ends) != 2 or not all(edge_matches(b, i, k) and continuous(b, i, k) for k in ends):
        return
    bb, pos = load["at"]
    some = only(k for k in ends if b.events[k]["at"] == load["at"] and b.events[k]["successor"] == [bb, pos+1])
    if some is None:
        return
    none = only(k for k in ends if k != some)
    e = b.events[none]
    block = e["at"][0]
    if e["at"] != b.blocks[block]["end"] or result["successor"] != [block, 0] or e["successor"][1] != 0:
        return
    op = only(u for u in b.peers(e["at"], "Move") if b.events[u]["op"] == "SwitchInt")
    d = b.definition(op) if op is not None else None
    if d is None or b.events[d]["op"] != "Discriminant" or b.events[d]["input"] != result["place"]:
        return
    yes, no = only(outcomes(b, bb)), only(outcomes(b, e["successor"][0]))
    if (not yes or not no or yes[:3] != ("variant", "Some", block)
            or yes[4] != d or no != ("variant", "None", block, e["successor"][0], d)):
        return
    text = "The immutable borrow of this guard ends at None or after copying through Some’s reference."
    return (none, some), text, [*via, d, op, read]


def outcome(b, i):
    j, a = maker_of(b, i), ref(b, i)
    if j is None or a is None or b.events[i]["kind"] != "Shared" or b.events[j]["k"] != "CallResult":
        return
    producer = call(b, j)
    if (not producer or not producer.written or producer.site["macros"]
            or b.events[j]["successor"] != b.events[i]["at"] or producer.site != b.site(i)):
        return
    moved = sole(b, a, {"Move"})
    arg = moved is not None and argument(b, a, moved)
    if not arg or arg[1] != 1 or len(arg[0].args) != 1:
        return
    c = arg[0]
    p = assertion(b, i, j, c) or guard_copy(b, i, j, c)
    if not p:
        return
    ends, text, path = p
    l = b.events[j]["place"]["local"]
    hits = []
    for t in b.overlays[1, l]:
        m = t.m
        if (not visible(b, producer, t) or not link(b, m.endpoints[1], l)
                or m.line != written_row(b, i)
                or not only(u for u in b.lines[m.line] if u.m.endpoints == m.endpoints
                            and u.m.symbols == m.symbols and u.m.lane == m.lane and temporary(b, producer, u.m))
                or any(not on_site(b, k, m) or not qualifier(b, k)(m, seq, 0, 2)
                       for seq in t.words for k in (i, *ends))):
            continue
        hit = phrase(t, [f"This temporary receives the value returned by {producer.target()}.", text],
                     [f"This temporary holds {producer.target()}’s result.", text])
        if hit:
            hits.append(hit)
    hit = only(hits)
    if hit:
        return (i, *ends), [hit], (j, a, moved, c.result, *path)
