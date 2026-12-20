"""Verify the physical placement and wording of a temporary loan."""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import on_site, qualifier
from rv3_cut_inputs import consistent, drop
from rv3_destruction import path_context
from rv3_link_address import formal
from rv3_link_arguments import temporary
from rv3_observe import only
from rv3_paths import written_row


def phrase(t, left, right, *, cue="", whole=True):
    """Exactly one occurrence with the same complete path in each style."""
    hits = []
    for seq, parts in zip(t.words, (left, right), strict=True):
        want = [(cue if not j else "", word) for j, word in enumerate(parts)]
        start = only(k for k in range(1 + len(seq) - len(parts)) if seq[k:k + len(parts)] == want)
        if start is None or whole and (start or len(parts) != len(seq)):
            return
        if any(seq.count(part) != 1 for part in want):
            return
        hits.append([start, len(parts)])
    return (t.target, *hits)


def right_row(b, v, t):
    m = t.m
    return (m.hit and m.line == m.end and m.role in ("arrow", "dot")
            and all(on_site(b, k, m) for k in (v.maker, v.issue, v.store, v.end, v.final))
            and all(qualifier(b, k)(m, seq, 0, 1) for seq in t.words for k in (v.issue, v.end)))


def link(b, h, l):
    k = b.d.temp_bindings.get(h)
    return (k and (k.body, k.local) == (b.body, l) and k.name == b.d.columns.get(h)
            and (k.start, k.stop, k.line) == (*b.v[l]["source"]["callsite"], b.v[l]["source"]["line"]))


def position(v):
    return "" if v.count == 1 else f" as argument {v.slot}"


def argument_text(v, maker, numbered):
    reference = "an immutable" if v.how == "immutably" else "a mutable"
    slot = position(v) if numbered else ""
    return ([f"This temporary receives the value returned by {maker}.",
             f"{v.name} receives {reference} reference to this temporary{slot}.",
             f"This borrow ends when {v.name} returns."],
            [f"This temporary holds {maker}’s result.", f"{v.name} borrows it {v.how}{slot} for the call."])


DESTROY = (["Rust drops this temporary here."], ["This temporary dropped."])


def dot_text(b, v):
    d = b.events[v.maker]
    if v.style == "through":
        word = f"The immutable borrow of this temporary ends when {v.name} returns."
        yield [word], [word]
        return
    if v.style == "double":
        word = f"The immutable borrows of this temporary and its reference end when {v.name} returns."
        yield [word], [word]
        return
    if v.style == "receiver" and (b.v[v.local]["ty"] != "std::string::String"
            or not b.site(v.maker)["macros"] or b.site(v.maker)["macros"][-1][-1] != "format"):
        return
    if v.style not in ("receiver", "slice", "direct"):
        return
    base = f"{v.name} borrows this temporary {v.how}{position(v)}"
    yield [base + " until the call returns."], [base + " for the call."]
    # Where Brief uses "it", require the entire antecedent on the
    # same dot, including the exact number of fields or elements.
    if v.count != 1 or not d.get("aggregate"):
        return
    a = d["aggregate"]["arity"]
    if v.style == "slice":
        yield ([f"This temporary now holds an array with {a} elements.", base + " until the call returns."],
               [f"This temporary holds an array ({a} elements).", f"{v.name} borrows it immutably for the call."])
    elif d["aggregate"]["kind"] == "tuple" and v.style == "direct" and v.how == "immutably":
        yield ([f"This temporary now holds a tuple with {a} fields.",
                f"{v.name} receives an immutable reference to this temporary.", f"This borrow ends when {v.name} returns."],
               [f"This temporary holds a tuple ({a} fields).", f"{v.name} borrows it immutably for the call."])


def array_items(b, v, count):
    """Match every moved element in index order to a visible producer."""
    items = list(b.peers(b.events[v.maker]["at"], "Move"))
    if len(items) != count or b.v[v.local]["ty"] != f"[std::string::String; {count}]":
        return
    left = [f"This temporary now holds an array with {count} elements."]
    right = [f"This temporary holds an array ({count} elements)."]
    for i in range(count):
        k = only(k for k in items if b.events[k]["ordinal"] == i)
        j = None if k is None else b.definition(k)
        if j is None or b.events[j]["k"] != "CallResult" or not consistent(b, [j]):
            return
        src = call(b, j)
        item = b.events[k]
        if (not src.written or not src.target() or src.target() not in src.names()
                or b.events[j]["place"] != item["place"] or item["place"]["projection"]
                or item["copy_type"] or not item["move_out"]
                or b.events[j]["type"] != item["type"] or item["type"] != "std::string::String"):
            return
        left.append(f"element {i} of this temporary now owns a String moved from {src.target()}’s result.")
        right.append(f"element {i} of this temporary gets a String from {src.target()} (moved).")
    return left, right


def caption(b, v, t, long, short):
    """A leading creation or coercion must be true in its own right.
    Cite just the following loan and drop. Refuse all other context.
    """
    full = long + DESTROY[0], short + DESTROY[1]
    direct = phrase(t, *full)
    if direct:
        return direct
    typ = b.v[v.local]["ty"]
    agg = b.events[v.maker].get("aggregate")
    prefix = None
    if v.style == "through" and typ == "std::string::String":
        stage = only(k for k in v.via if b.events[k].get("callee") == "std::ops::Deref::deref")
        label = formal(b, call(b, v.final), v.slot)
        if label and stage is not None and erased(b.events[stage]["type"]) == "&str":
            dest = f"{label} in {v.name}"
            prefix = (["Rust uses Deref to coerce &String to &str.",
                       f"{dest} receives an immutable reborrow of the resulting slice."],
                      ["Coercion from &String to &str via Deref.",
                       f"Immutable reborrow of the resulting slice for {dest}."])
    elif v.style == "double" and agg and agg["kind"] == "struct" and agg["adt"] == typ == agg["name"]:
        prefix = [f"This temporary now owns a {typ}."], [f"This temporary owns a new {typ}."]
    elif v.style == "slice" and agg and len(long) == 1:
        prefix = array_items(b, v, agg["arity"])
    if (prefix and all(seq == [("", word) for word in pre + tail]
                       for seq, pre, tail in zip(t.words, prefix, full, strict=True))):
        return phrase(t, *full, whole=False)


def dot(b, v, t, deaths):
    m = t.m
    h = m.handle
    if (m.role != "dot" or m.endpoints != (h, None) or m.column != b.d.columns.get(h)
            or not link(b, h, v.local) or m.binding != b.d.temp_bindings[h]
            or not right_row(b, v, t) or not on_site(b, deaths[0], m)):
        return
    context = path_context(b, deaths[0], t)
    if not context or context[0] != "this temporary":
        return
    for long, short in dot_text(b, v):
        hit = caption(b, v, t, long, short)
        if hit and all(context[1](m, seq, len(seq)-1, 1) for seq in t.words):
            return hit


def arrow(b, v, t):
    m = t.m
    c = call(b, v.maker)
    if (v.style != "direct" or m.role != "arrow" or m.endpoints[0] or not c or not c.written
            or c.site["macros"] or c.target() not in c.names() or not right_row(b, v, t)
            or not link(b, m.endpoints[1], v.local)
            or not only(u for u in b.lines[m.line] if u.m.endpoints == m.endpoints
                        and u.m.symbols == m.symbols and u.m.lane == m.lane and temporary(b, c, u.m))):
        return
    return phrase(t, *argument_text(v, c.target(), False))


def receipt(b, v):
    deaths = drop(b, v)
    if not deaths:
        return
    found = []
    for t in b.lines[written_row(b, v.end)]:
        hit = arrow(b, v, t) or dot(b, v, t, deaths)
        if hit:
            found.append(hit)
    hit = only(found)
    if hit:
        return v.ids, [hit], v.via + deaths
