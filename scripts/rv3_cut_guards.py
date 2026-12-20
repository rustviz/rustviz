"""The immutable view supplied for a pattern guard ends on both outcomes."""
from rv3_contact import column, lane
from rv3_cut_text import phrase
from rv3_end_origins import both_exits, switch
from rv3_link_call_ends import continuous
from rv3_link_guard_slots import view_pair
from rv3_link_guards import origin, selected_lane, same_edge
from rv3_observe import only
from rv3_paths import outcomes, written_row


def sibling_source(b, i, variant):
    """A later receipt on the same target must name the actual producer.
    An Option returned by a call and one built around its result have
    distinct sources. Check the sole operand of the latter construction.
    """
    from rv3_arguments import sole
    from rv3_calls import call
    from rv3_cut_inputs import consistent
    from rv3_transfers import noncopy, using
    p = b.events[i]["place"]
    l = p["local"]
    j = only(b.defs[l])
    if (j is None or not b.reaches(j, i) or b.events[j]["place"] != dict(local=l, projection=[])
            or b.events[j]["type"] != b.v[l]["ty"] or b.site(j)["macros"]):
        return
    def producer(k):
        c = call(b, k)
        if (c and c.result == k and c.written and c.target() in c.names()
                and not c.site["macros"] and consistent(b, [k])):
            return "the result of " + c.target()
    maker = b.events[j]
    if maker["k"] == "CallResult":
        src = producer(j)
        if src and variant == "Some" and maker["type"] == "std::option::Option<std::string::String>":
            return "the String in " + src
        return
    a = maker.get("aggregate")
    n = only(b.peers(maker["at"], "Move"))
    if (not a or a["kind"] != "enum" or a["name"] != variant or a["arity"] != 1
            or a["fields"] != ["0"] or a["constants"] or a["destructor"]
            or p["projection"] != [{"downcast": a["variant"]}, {"field": 0}]
            or n is None or not noncopy(b.events[n]) or b.events[n]["ordinal"] != 0
            or b.events[n]["op"] != "Aggregate" or b.events[n]["type"] != "std::string::String"):
        return
    k = b.definition(n)
    if (k is None or sole(b, k) != n or b.events[k]["type"] != b.events[n]["type"]
            or b.site(k)["macros"] or not (b.site(j)["span"][0] <= b.site(k)["span"][0]
                                           < b.site(k)["span"][1] <= b.site(j)["span"][1])):
        return
    if b.events[k]["k"] == "CallResult":
        return producer(k)
    u = using(b, k)
    if u is None or not noncopy(b.events[u]) or b.events[u]["place"]["projection"]:
        return
    home = b.events[u]["place"]
    name = b.root(home["local"])
    info = only(r for r in b.v[home["local"]]["names"] if r["place"] == home and r["name"] == name)
    if (info and b.source(u) == name and b.site(k) == b.site(u)
            and b.events[u]["type"] == b.events[k]["type"]
            and only(h for h in b.d.hir["use"] if h[4] == b.owner and h[9] == name
                     and list(h[:2]) == b.site(u)["span"] and list(h[5:7]) == info["source"]["span"])):
        return "the value moved from " + name


def explicit_drop(b, slot):
    from rv3_arguments import sole
    from rv3_calls import call
    from rv3_cut_inputs import consistent
    from rv3_transfers import noncopy, using
    u = only(k for k in b.users[slot] if b.events[k]["k"] == "Move")
    if u is None or not noncopy(b.events[u]) or b.events[u]["place"]["projection"]:
        return
    j = only(b.peers(b.events[u]["at"], "Assignment"))
    n = None if j is None else sole(b, j)
    if (n is None or using(b, j) != u or not noncopy(b.events[n])
            or b.events[u]["type"] != b.events[j]["type"] or b.events[n]["type"] != b.events[j]["type"]):
        return
    k = only(b.peers(b.events[n]["at"], "CallResult"))
    c = None if k is None else call(b, k)
    return (c and c.written and c.args == {1: n} and c.target() == "drop"
            and c.block.get("callee") == "std::mem::drop" and consistent(b, [k])
            and c.block["arguments"] == [b.site(u)])


def printed_sibling(b, slot):
    """Reject a print-and-drop companion on a binding that moved away."""
    use = only(k for k in b.users[slot] if b.events[k]["k"] in {"Move", "Borrow"})
    death = only(k for k in b.users[slot] if b.events[k]["k"] == "DropSite")
    return (use is not None and death is not None and b.events[use]["k"] == "Borrow"
            and b.events[use]["kind"] == "Shared" and not b.events[use]["place"]["projection"]
            and b.site(use)["macros"] and b.site(use)["macros"][-1][-1] == "println"
            and b.events[death]["drop_live"] and not b.events[death]["place"]["projection"]
            and b.reaches(use, death))


def siblings(b, t, hit, slot, x, g, variant, i):
    """The same dot can contain ownership after a successful guard.
    Permit the paired acquisition, transfer and disposal of that
    binding under its own success cue. Never let these stand in for
    a loan of the matched place while evaluating the guard.
    """
    import re
    (_, (a, n), (z, m)) = hit
    if a != z or n != m:
        return False
    left = t.words[0][:a] + t.words[0][a+n:]
    right = t.words[1][:a] + t.words[1][a+n:]
    if not left and not right:
        return True
    if len(left) != len(right) or len(left) not in (2, 5):
        return False
    expr = b.d.source[g[0]:g[1]].decode()
    success = f"When matching {variant} and {expr}, " if variant else "If the guard succeeds, "
    if b.v[slot]["ty"] != "std::string::String":
        return False
    if left[0] != (success, f"{x} now owns a String.") or right[0] != (success, f"{x} owns a String."):
        return False
    src = re.fullmatch(re.escape(x) + r" receives (the (?:(?:String in |second field of )?(?:the )?result of |value moved from )\w+)\.", left[1][1])
    if not src or left[1][0] != success or right[1] != (success, f"store {src[1]} in {x}."):
        return False
    if variant and src[1] != sibling_source(b, i, variant):
        return False
    if len(left) == 2:
        return True
    for dest in ("", " into drop"):
        if bool(variant) != bool(dest) or dest and not explicit_drop(b, slot):
            continue
        if (left[2:] == [(success, f"{x}’s resource has moved{dest}."), ("", f"You can’t use {x}."),
                         (success, f"{x} goes out of scope.")]
                and right[2:] == [(success, f"{x} moved{dest}."), ("", "Unusable."),
                                  (success, f"{x} leaves scope.")]):
            return True
    return (printed_sibling(b, slot)
            and left[2:] == [(success, f"the immutable borrow of {x} ends when the call in println! returns."),
                         (success, f"{x} goes out of scope."), ("", "Its resource is dropped.")]
            and right[2:] == [(success, f"the immutable borrow of {x} ends on return in println!."),
                              (success, f"{x} goes out of scope."), ("", "Resource dropped.")])


def occurrence(b, span, binding, name, m):
    """An actual source use of this pattern, on its own column."""
    return (tuple(span) in b.d.tokens[m.handle] and b.d.source[slice(*span)].decode() == name
            and only(row for row in b.d.hir["use"] if row[:2] == tuple(span) and row[4] == b.owner
                     and row[5:7] == tuple(binding) and row[9] == name))


def selected(b, n, pair, ends, t):
    """A negated boolean receiver test on the guard view.
    The zero edge selects the binding. The other edge must release
    the same view before another pattern can be considered.
    """
    from rv3_borrows import issue_store, issued
    from rv3_calls import call
    from rv3_cut_inputs import argument, consistent, written

    i, a, g, name, put, _ = pair
    loan = b.events[i]
    choice = only(k for k in ends if switch(b, k))
    if choice is None:
        return
    fail = b.events[choice]
    bb = b.events[put]["at"][0]
    alt = fail["successor"][0]
    split = b.blocks[fail["at"][0]]
    if (fail["successor"] != [alt, 0] or bb == alt or fail["at"][1] != 0
            or split.get("switch") != [["0", bb]] or split.get("otherwise") != alt
            or split.get("invalid") or not split.get("tested")
            or set(map(tuple, split["targets"])) != {(bb, 0), (alt, 0)}
            or any(not block["checked"] or block["targets"] != block["checked_targets"]
                   or block["cleanup"] or not block["real"]
                   for block in (split, b.blocks[alt], b.blocks[bb]))):
        return
    tested = only(b.peers(fail["at"], "Move", split["tested"]))
    j = None if tested is None else b.definition(tested)
    c = None if j is None else call(b, j)
    if (not c or c.result != j or c.args.keys() != {1} or not consistent(b, [j])
            or b.events[j]["place"] != split["tested"] or b.events[j]["type"] != "bool"
            or b.events[j]["successor"] != fail["at"] or b.events[tested]["type"] != "bool"
            or b.events[tested].get("op") != "SwitchInt" or not b.events[tested].get("move_out")
            or b.pred[tuple(fail["at"])] != {tuple(b.events[j]["at"])}
            or b.site(choice) != c.site or b.site(tested) != c.site):
        return
    # Check the HIR receiver resolves to the guard binding. Check
    # the MIR receiver was actually reborrowed from that view.
    send = c.args[1]
    store = b.definition(send)
    ref = None if store is None else issued(b, store)
    if (ref is None or b.events[ref]["place"] != dict(local=loan["store"]["local"], projection=["deref"])
            or b.events[ref]["kind"] != "Shared" or b.events[ref]["loan"] is not None
            or not b.events[store].get("auto_ref") or issue_store(b, ref) != store
            or b.site(ref) != b.site(store) or not b.reaches(a, ref) or not argument(b, store, send)):
        return
    who = b.site(ref)["span"]
    start, stop = c.site["span"]
    if (not written(b, c, 1, "method", who) or c.block.get("bare_receiver") != who
            or b.site(ref)["callsite"] != who or b.site(ref)["macros"]
            or who[0] != start or not g[0] < start < stop == g[1]
            or b.d.source[g[0]:start].strip() != b"!"
            or not occurrence(b, who, b.site(n)["span"], name, t.m)
            or c.block["callee"] != "std::string::String::" + c.target()):
        return
    # On the same dot the successful arm describes field one of a
    # tuple. Verify that source too before accepting this arrangement.
    src = loan["place"]
    maker = only(b.defs[src["local"]])
    before = None if maker is None else call(b, maker)
    if (not before or before.result != maker or not before.written or not consistent(b, [maker])
            or before.target() not in before.names() or before.site["macros"]
            or not b.reaches(maker, i) or src["projection"] != [{"field": 1}]
            or not b.v[src["local"]]["ty"].startswith("(")
            or b.events[maker]["place"] != dict(local=src["local"], projection=[])):
        return
    cue = "If the guard succeeds, "
    label = f"the second field of the result of {before.target()}"
    if (len(t.words[0]) == len(t.words[1]) == 7
            and t.words[0][1] == (cue, f"{name} receives {label}.")
            and t.words[1][1] == (cue, f"store {label} in {name}.")
            and t.words[0][4] == (cue, f"{name}’s resource has moved.")
            and t.words[1][4] == (cue, f"{name} moved.")):
        return maker, ref, store, send, j, tested


def guard(b, n):
    pair = view_pair(b, n)
    if not pair:
        return
    i, a, g, name, put, read = pair
    q = b.events[i]
    ends = both_exits(b, i, g)
    if (not ends or b.raw["loans"][q["loan"]].get("activate") is not None
            or not b.scratch(q["place"]["local"]) or not q["place"]["projection"]
            or b.events[read]["k"] != "Move" or b.events[read]["copy_type"]
            or any(not continuous(b, i, u) or not same_edge(b, i, u) for u in ends)):
        return
    # Match arms share the guard's source row. Only the non-switch
    # exit is immediately followed by the successful pattern transfer.
    final = only(u for u in ends if not switch(b, u))
    if final is None:
        return
    k, j = b.events[final]["successor"]
    if b.events[put]["at"] != [k, j+1]:
        return
    choices = outcomes(b, q["at"][0])
    cue = ""
    if choices:
        proof = origin(b, n)
        if (not proof or not proof[5] or proof[3] != name or len(choices) != 1
                or choices[0][:2] != ("variant", proof[5])):
            return
        cue = f"In the {proof[5]} arm, "
    hits = []
    place = b.events[put]["place"]["local"]
    span = tuple(b.site(n)["span"])
    for t in b.lines[written_row(b, n)]:
        m = t.m
        if (m.role != "dot" or not m.binding or m.line != m.end or m.endpoints != (m.handle, None)
                or not b.d.on_branch(m) or not selected_lane(b, g, m, g[6]) or not lane(b, n, m, anchor=False)
                or (m.binding.start, m.binding.stop) != span or m.binding.name != name
                or span not in b.d.tokens[m.handle] or not (x := column(b, place, m))):
            continue
        cap = "the" if cue else "The"
        words = [f"Rust borrows the value matched by {x} immutably until the guard ends.",
                 f"You can’t move or reassign {x} during the guard."]
        short = [f"{cap} immutable borrow of {x}’s matched value ends with the guard.",
                 "No move or reassignment during the guard."]
        hit = phrase(t, words, short, cue=cue, whole=False)
        if hit and siblings(b, t, hit, place, x, g, choices[0][1] if choices else None, i):
            extra = () if choices else selected(b, n, pair, ends, t)
            if extra is not None:
                hits.append((hit, extra))
    found = only(hits)
    if found:
        hit, extra = found
        return (n, i, *ends), [hit], (a, put, read, *extra)
