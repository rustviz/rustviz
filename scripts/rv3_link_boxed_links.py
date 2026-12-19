"""A complete record argument to Box::new, with a child link or a cursor.

A receipt for the record does not name any individual None fields.
Check them for consistency but leave those operations out of the claim.
"""
from rv3_arguments import sole
from rv3_calls import call
from rv3_contact import anchors, on_site, resolved_use
from rv3_link_nested import ordinary
from rv3_link_offers import member
from rv3_link_patterns import path_to
from rv3_link_prepared_refs import anchored, initializer
from rv3_link_result_inputs import argument, box, product
from rv3_link_tuple_payloads import transfer
from rv3_link_updates import dot
from rv3_link_whole_writes import edge
from rv3_observe import only, quote
from rv3_paths import cycle, outcomes
from rv3_receipts import inputs
from rv3_transfers import noncopy, using
from rv3_writes import written


def link(b, i, full):
    e = b.events[i]
    s = e.get("aggregate")
    tag, n = ("Some", 1) if full else ("None", 0)
    return (e["op"] == "Aggregate" and not e["fields"] and not e["unsize_slice"]
            and s == dict(kind="enum", adt="Option", name=tag, arity=n, fields=["0"] * n,
                          constants=[], destructor=False, variant=n)
            and (full or b.source(i) == tag and inputs(b, i) == {}))


def record(b, i):
    s = product(b, i)
    if (not s or s["kind"] != "struct" or s["variant"] != 0 or s["destructor"] or s["constants"]
            or s["arity"] not in (2, 3) or s["adt"] != s["name"] or s["name"] != b.events[i]["type"]
            or not s["name"].isidentifier() or not all(x.isidentifier() for x in s["fields"])
            or b.source(i).partition("{")[0].strip() != s["name"]):
        return
    pair = argument(b, i)
    if not pair:
        return
    c, j = pair
    w = b.events[c.result]
    if (not box(b, c, s["name"]) or transfer(b, j, c.argument(0)[:2]) != i or not noncopy(b.events[j])
            or not w["repr"]["glue"] or b.events[j]["repr"] != b.events[i]["repr"]
            or c.written[2] != c.written[3] or c.block["arguments"] != [b.site(i)]):
        return
    slots = inputs(b, i)
    if not slots:
        return
    steps = []
    for p in range(s["arity"]):
        n = slots[p]
        span = member(b, i, n)
        k = transfer(b, n, span) if span else None
        if (k is None or b.site(n) != b.site(i) or b.events[n]["fields"]
                or b.events[k]["repr"] != b.events[n]["repr"] or b.events[k]["fields"]
                or b.events[k]["unsize_slice"]
                or steps and (steps[-1][2][1] >= span[0] or not path_to(b, steps[-1][0], k))):
            return
        steps.append((k, n, span))
    return c, j, s, steps


def function(b, c, m, words):
    # The arrow into the call places the source before the function.
    return only(t for t in b.lines[m.line] if t.m.role == "fn" and t.m.end == m.end and not t.m.lane
                and t.m.symbols == (m.symbols[0], c.target()) and t.m.endpoints == m.endpoints
                and c.written[6:8] in b.d.tokens.get(t.m.handle, ()) and on_site(b, c.result, t.m)
                and b.binding(t.m, m.handle) == m.binding and t.m.words == [words, words])


def inputs_from(b, n):
    p = b.events[n]["place"]
    l = p["local"]
    s = b.site(n)
    if (p["projection"] or b.events[n]["fields"] or not b.root(l) or b.v[l]["guard_ref"]
            or s["macros"] or s["span"] != s["callsite"] or not resolved_use(b, l, s["span"], True)):
        return
    for t, name in anchors(b, l):
        m = t.m
        if (not dot(b, n, m) or not anchored(b, m) or m.lane or m.column != name
                or m.symbols[0].partition("@")[0] != name or name != b.source(n)):
            continue
        if only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == tuple(s["span"])
                and h[5:7] == (m.binding.start, m.binding.stop) and h[-1] == name):
            yield t, name


def child(b, i, c, j, s, steps, phrase):
    k, sent, span = steps[1]
    first, arg, slot = steps[0]
    w = b.events[c.result]
    ty = w["type"]
    dest = w["place"]["local"]
    if (not b.root(dest) or w["place"]["projection"] or b.v[dest]["ty"] != ty
            or not link(b, k, True) or not noncopy(b.events[sent]) or outcomes(b, w["at"][0])
            or b.events[k]["type"] != f"std::option::Option<{ty}>" or not noncopy(b.events[arg])):
        return
    box_input = (inputs(b, k) or {}).get(0)
    inner = member(b, k, box_input) if box_input is not None else None
    stage = transfer(b, box_input, inner) if inner else None
    read = using(b, stage) if stage is not None else None
    if (read is None or not noncopy(b.events[read]) or not noncopy(b.events[box_input])
            or b.v[b.events[read]["place"]["local"]]["ty"] != ty
            or b.events[read]["type"] != ty or b.events[box_input]["type"] != ty
            or b.site(read) != b.site(stage) or b.site(box_input) != b.site(k)
            or b.events[read]["repr"] != w["repr"] or b.events[stage]["fields"]
            or b.events[stage]["unsize_slice"]):
        return
    f = call(b, first)
    if (not ordinary(b, f) or f.result != first or f.target() != "String::from" or f.args
            or f.written[:2] != slot or f.written[-2:] != (1, "call") or not f.argument(0)
            or f.block["callee"] != "std::convert::From::from" or f.block["arguments"][0]["span"] != list(f.argument(0)[:2])
            or b.events[first]["type"] != "std::string::String"
            or not only(q for q in b.d.hir["literal"] if q[4] == b.owner and q[:2] == f.argument(0)[:2])):
        return
    origin = only(inputs_from(b, read))
    if not origin:
        return
    source, name = origin
    src = source.m
    glyph = function(b, c, src, c.target())
    if not glyph or inner not in b.d.tokens[src.handle]:
        return
    goal = f"the Some value for field {s['fields'][1]} of Box::new’s argument."
    moved = source.match([quote(f"{name}’s resource has moved."), quote(f"You can’t use {name}."),
                          quote(f"This provides the value moved from {name} for {goal}")],
                         [quote(f"{name} moved."), quote("Unusable."),
                          quote(f"The value moved from {name} supplies {goal}")])
    if not moved or any(a for seq in source.words for a, _ in seq):
        return
    head = f"field {s['fields'][0]} of Box::new’s argument."
    for t, title in anchors(b, dest):
        m = t.m
        if (m.lane or not dot(b, c.result, m) or not anchored(b, m) or not on_site(b, first, m)
                or not initializer(b, c.result, m.binding) or m.symbols[0].partition("@")[0] != title):
            continue
        fn = only(u for u in b.lines[m.line] if u.m.role == "fn" and u.m.end == m.end and not u.m.lane
                  and u.m.handle == glyph.m.handle and u.m.endpoints == (None, m.handle)
                  and u.m.symbols == (c.target(), m.symbols[0]) and u.m.words == [c.target(), c.target()]
                  and b.binding(u.m, m.handle) == m.binding)
        if not fn:
            continue
        receipt = t.match([quote(f"{title} now owns a Box."), quote("The result of String::from moves into " + head),
                           quote(phrase)], [quote(f"{title} owns a Box."), quote("Move from String::from’s result into " + head),
                                           quote(phrase)])
        if receipt and not any(a for seq in t.words for a, _ in seq):
            yield [first, arg, read, stage, box_input, k, sent, i, j], [moved, receipt], [c.result]


def exit_case(b, i, put):
    case = only(outcomes(b, b.events[i]["at"][0]))
    if not case or case[:2] != ("variant", "None"):
        return
    _, _, test, target, q = case
    e = b.events[q]
    block = b.blocks[test]
    p = b.events[put]["place"]
    if (e.get("op") != "Discriminant" or e["input"] != p or block["tested"] != e["place"]
            or not cycle(b, test) or cycle(b, target) or b.events[i]["at"][0] != target
            or not e["variants"] or [(x["name"], x["index"], x["arity"]) for x in e["variants"]]
            != [("None", 0, 0), ("Some", 1, 1)]):
        return
    x, y = b.site(q)["span"]
    loop = only(h for h in b.d.hir["cycle"] if h[4] == b.owner and h[0] < x < y < h[1] < b.site(put)["span"][0])
    if (not loop or not resolved_use(b, p["local"], [x, y], True)
            or b.source(q) != b.root(p["local"]) or only(outcomes(b, b.events[put]["at"][0])) != case):
        return
    pat = only(h for h in b.d.hir["while_pattern"] if h[4:8] == loop[:4] and h[1] < x)
    switch = dict(block["switch"])
    if (len(switch) != len(block["switch"]) or switch.get("1") in (None, target)
            or not cycle(b, switch["1"]) or switch.get("0", block["otherwise"]) != target):
        return
    if pat and switch.keys() == {"1"} and b.d.source[pat[0]:pat[1]].startswith(b"Some("):
        return q, "After the loop ends on None, "
    if pat or switch.keys() != {"0", "1"}:
        return
    arm = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == "match"
               and loop[0] < h[7] < x < y < h[0] < h[1] < h[8] < loop[1]
               and b.d.source[h[11]:h[12]] == b"None")
    if (arm and arm[:4] in b.d.hir["break"] and b.d.source[arm[0]:arm[1]] == b"break"
            and only(h for h in b.d.hir["jump"] if h[:5] == arm[:5] and h[6:] == (loop[5], "break"))):
        return q, "When Rust matches None, "


def cursor(b, i, c, j, s, steps, phrase):
    sent = sole(b, c.result)
    root = only(b.peers(b.events[sent]["at"], "Assignment")) if sent is not None else None
    if (root is None or not link(b, root, True) or member(b, root, sent) != c.written[:2]
            or transfer(b, sent, c.written[:2]) != c.result or not noncopy(b.events[sent])
            or b.site(sent) != b.site(root) or b.events[root]["type"] != f"std::option::Option<{b.events[c.result]['type']}>"):
        return
    a = sole(b, root)
    put = only(b.peers(b.events[a]["at"], "Assignment")) if a is not None else None
    edit = written(b, put) if put is not None else None
    if (not edit or edit[-1] != "assign" or using(b, put) != a or transfer(b, a, edit[10:12]) != root
            or not noncopy(b.events[a]) or b.site(a) != b.site(put) or b.events[a]["type"] != b.events[put]["type"]
            or list(edit[6:8]) != b.site(put)["span"] or not (drops := edge(b, root, put)) or len(drops) != 2):
        return
    p = b.events[put]["place"]
    l = p["local"]
    if (p["projection"] != ["deref"] or not b.root(l) or not b.v[l]["ref"] or b.v[l]["immutable_ref"]
            or b.v[l]["ty"] != "&mut " + b.events[put]["type"] or not resolved_use(b, l, list(edit[6:8]), False)
            or (branch := exit_case(b, i, put)) is None):
        return
    at = b.events[put]["at"]
    write = only(q for q in b.peers(at, "ReferentWrite") if b.events[q]["place"] == p)
    last = only(q for q in b.peers(at, "ReferenceLastUse")
                if b.events[q]["place"] == dict(local=l, projection=[]) and not b.events[q]["also_defines"])
    if write is None or last is None or b.site(write) != b.site(put) or b.site(last) != b.site(put):
        return
    stage, arg, span = steps[0]
    n = using(b, stage)
    if (n is None or b.events[n]["k"] != "Copy" or not b.events[n]["copy_type"] or b.events[n]["move_out"]
            or not b.v[b.events[n]["place"]["local"]]["copy_type"]
            or b.v[b.events[n]["place"]["local"]]["ty"] != b.events[n]["type"]
            or b.events[n]["type"] != b.events[arg]["type"] or not b.events[arg]["copy_type"]
            or b.site(stage) != b.site(n) or b.events[n]["repr"] != b.events[stage]["repr"]):
        return
    origin = only(inputs_from(b, n))
    if not origin:
        return
    source, name = origin
    test, cue = branch
    giving = f"a copy of {name} for field {s['fields'][0]} of Box::new’s argument."
    text = [f"This copies the value in {name}.", "This provides " + giving]
    small = [f"Copy from {name}.", f"a copy of {name} supplies field {s['fields'][0]} of Box::new’s argument."]
    glyph = function(b, c, source.m, cue + phrase)
    if not glyph or name != s["fields"][0]:
        return

    def context(m, seq, start, size):
        return start == 0 and [x for x, _ in seq] == [cue] + [""] * (size - 1)

    copied = source.match(["[Tt]" + quote(text[0][1:]), quote(text[1])],
                          ["[Cc]" + quote(small[0][1:]), quote(small[1])], context=context)
    taken = glyph.match(quote(phrase), quote(phrase), context=context)
    if not copied or not taken:
        return
    for t, dst in anchors(b, l):
        m = t.m
        if (not dot(b, put, m) or not anchored(b, m) or m.lane or b.source(put) != "*" + dst
                or m.symbols[0].partition("@")[0] != dst or not on_site(b, c.result, m)
                or not only(h for h in b.d.hir["use"] if h[4] == b.owner and edit[6] <= h[0] < h[1] <= edit[7]
                            and h[5:7] == (m.binding.start, m.binding.stop) and h[:2] in b.d.tokens[m.handle])):
            continue
        left = [f"Rust drops the old value in *{dst} before replacing it.", f"This assignment writes a new value to *{dst}.",
                f"This is the last direct use of the current reference in {dst}.",
                f"The Some payload of (*{dst}) receives the result of Box::new."]
        right = [f"old value in *{dst} dropped.", f"*{dst} is written here.",
                 f"Last direct use of the current reference in {dst}.",
                 f"Store the result of Box::new in the Some payload of (*{dst})."]
        hit = t.match(list(map(quote, left)), list(map(quote, right)), context=context)
        if hit:
            details = [n, stage, c.result, sent, root, a]
            via = [arg, test, *drops, put, write, last]
            # For an explicit None break, the private copy and the
            # variant replacement have their own readings.
            if cue == "When Rust matches None, ":
                yield [i, j], [copied, taken, hit], [*via, *details]
            else:
                yield [i, j, *details], [copied, taken, hit], via


def boxed_links(b):
    for i in b.kind["Assignment"]:
        if b.events[i].get("aggregate") and (data := record(b, i)):
            c, j, s, steps = data
            fresh = b.events[steps[0][0]]["k"] == "CallResult"
            extra = steps[2 if fresh else 1:]
            if any(not link(b, k, False) or not noncopy(b.events[n])
                   or b.events[k]["type"] != f"std::option::Option<{b.events[c.result]['type']}>"
                   for k, n, _ in extra):
                continue
            phrase = "Box::new receives " + s["name"] + " { … }."
            route = child if fresh else cursor
            proof = only(route(b, i, *data, phrase))
            if proof:
                ids, hits, via = proof
                if not any(b.rows[k]["rule"] or b.reasons[k] for k in ids):
                    b.record(ids, hits, "boxed record with a child or a cursor", via=[*via, *(n for k, j, _ in extra for n in (k, j))])
