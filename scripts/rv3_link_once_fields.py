"""Consuming a callable stored in a field, as in (p.f)().

The root loses either its last field or the right to read the whole.
The projected dot, arrow and function glyph identify the moved field.
An owned result requires its own arrow and the actual destination dot.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, column, field_at, on_site, resolved_use
from rv3_link_branch_products import record
from rv3_link_initializers import destination
from rv3_link_patterns import path_to
from rv3_link_payloads import agreement
from rv3_link_updates import dot, say
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy, using


def invocation(b, i):
    j = using(b, i)
    if j is None:
        return
    e, stage = b.events[j], b.events[i]
    l = e["place"]["local"]
    path = e["place"]["projection"]
    slot = stage["place"]["local"]
    size = b.v[l].get("product_fields")
    if (len(path) != 1 or not isinstance(path[0], dict) or set(path[0]) != {"field"}
            or not size or not 0 <= path[0]["field"] < size or not only(e["fields"])
            or not noncopy(e) or not b.root(l) or b.body != b.owner or stage["unsize_slice"]
            or stage["place"]["projection"] or stage["fields"] or stage["successor"] is not None
            or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]
            or not b.scratch(slot) or b.v[slot]["copy_type"] or b.site(i) != b.site(j)):
        return
    local = b.v[slot]["ty"]
    # The local's display omits the implicit object lifetime. Keep the
    # full region-erased trait-object spelling on the three operands.
    ty = erased(e["type"])
    if local == "std::boxed::Box<dyn std::ops::FnOnce()>":
        local = "std::boxed::Box<(dyn std::ops::FnOnce() + '_)>"
    if local != ty or erased(stage["type"]) != ty:
        return
    sent = sole(b, i)
    if sent is None or b.definition(sent) != i:
        return
    move = b.events[sent]
    if (not noncopy(move) or move["op"] != "Call" or move["ordinal"] != 1 or move["fields"]
            or move["type"] != stage["type"] or move["place"] != stage["place"]
            or not move["repr"] == stage["repr"] == e["repr"]):
        return
    c = call(b, sent)
    if (not c or not c.written or c.written[-2:] != (0, "call")
            or b.events[c.result].get("callable") != "FnOnce"
            or not c.block["method"] or c.block["call_source"] != "Normal"
            or c.block["callee"] != "std::ops::FnOnce::call_once" or set(c.args) != {1, 2}
            or c.args[1] != sent or c.block["arguments"] != [b.site(j), c.site]
            or c.site != b.site(sent) or tuple(b.site(j)["span"]) != c.written[6:8]
            or tuple(c.site["span"]) != c.written[:2]
            or any(s["macros"] or s["lowering"] or s["span"] != s["callsite"] for s in (c.site, b.site(j)))):
        return
    arg = c.args[2]
    pack = b.definition(arg)
    if pack is None or sole(b, pack) != arg or not path_to(b, i, pack) or not path_to(b, pack, sent):
        return
    w, u = b.events[pack], b.events[arg]
    if (w["op"] != "Aggregate" or not w["unit"] or w["aggregate"] != dict(kind="tuple", arity=0, constants=[])
            or u["k"] != "Move" or not u["move_out"] or not u["copy_type"]
            or u["place"] != w["place"] or not u["type"] == w["type"] == "()"
            or not b.site(pack) == b.site(arg) == c.site == b.site(c.result)):
        return
    source = only(n for n in [*b.defs[l], *b.kind["Parameter"]]
                  if b.events[n]["place"] == dict(local=l, projection=[]) and b.reaches(n, j))
    if source is not None and not any(q != j and b.events[q]["k"] == "Move"
                                     and written_row(b, q) == written_row(b, j) for q in b.users[l]):
        return j, l, c, sent, [source, pack, arg]


def labels(b, j, l, c):
    e = b.events[j]
    number = e["place"]["projection"][0]["field"]
    h = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[:2] == c.written[6:8])
    if not h or h[-1] != only(e["fields"]) or not resolved_use(b, l, list(h[6:8]), True):
        return
    member = h[7] + 1, h[1] - 1
    for t, name in anchors(b, l):
        m = t.m
        key = m.binding
        label = name + "." + h[-1]
        if (not dot(b, j, m) or name != b.root(l) or m.symbols != (name, "")
                or b.d.by_definition.get((b.body, key.start, key.stop)) != key
                or not {h[6:8], (key.start, key.stop)} <= b.d.tokens[m.handle]
                or c.target() != "(" + label + ")" or h[6] != h[0]+1
                or {p[0] for p in b.d.members[key] if len(p) == 1} != set(range(b.v[l]["product_fields"]))
                or field_at(b.d.members[key], (number,)) != h[-1]
                or not only(u for u in b.d.hir["use"] if u[4] == b.owner and u[:2] == h[6:8]
                            and u[5:7] == (key.start, key.stop) and u[-1] == name)):
            continue
        if b.v[l]["product_fields"] == 1:
            full = [r"All fields moved\.", quote(f"Neither {name} nor any of its fields can be used as a value.")]
            brief = [quote(f"All fields moved out of {name}."), quote("No value left to read.")]
        else:
            full = "[Mm]" + quote(f"oving {label} out means you can’t use {name} as a whole.")
            brief = [quote(label + " moved out."), quote(f"You can’t use {name} as a whole.")]
        loss = say(b, j, t, full, brief)
        cue = agreement(t, loss)
        if (cue in (None, "On this path, ") or any(seq[sum(hit)-1][0]
                for seq, hit in zip(t.words, loss[1:], strict=True) if hit[1] > 1)
                or bool(cue) != bool(outcomes(b, e["at"][0])) or bool(cue) != bool(m.lane)):
            continue
        closure = e["type"].startswith("{closure@")
        goal = "the closure call" if closure else "the FnOnce call"
        text = "[Mm]" + quote(f"ove from {label} to {goal}.")
        for d in b.participants[l]:
            a = d.m
            if (not dot(b, j, a) or a.lane != m.lane or a.binding != key or a.symbols != (label, "")
                    or column(b, l, a, field=True) != label or member not in b.d.tokens[a.handle]):
                continue
            hit = say(b, j, d, text, text)
            if agreement(d, hit) == cue:
                yield label, a.handle, cue, text, [loss, hit]


def edges(b, j, l, c, name, h, cue, text):
    def attached(m):
        return (not m.lane and not m.binding and not m.column and m.line == m.end
                and m.endpoints == (h, h) and m.symbols == (name, name)
                and on_site(b, j, m) and on_site(b, c.result, m)
                and all(column(b, l, m, k, field=True) == name for k in (0, 1)))

    ts = [t for t in b.overlays[0, l] if t.m.role in ("arrow", "fn") and attached(t.m)]
    fn = only(t for t in ts if t.m.role == "fn")
    move = only(t for t in ts if t.m.role == "arrow")
    if not fn or not move or fn.m.words != [name, name]:
        return
    hit = say(b, j, move, text, text)
    if agreement(move, hit) == cue:
        return [hit, fn.match(quote(name), quote(name))]


def result(b, i, l, name, h, cue):
    e = b.events[i]
    k = e["place"]["local"]
    if (e["place"]["projection"] or not b.root(k) or only(b.defs[k]) != i
            or e["fields"] or e["unsize_slice"] or not e["successor"]
            or e["successor"][1] or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}
            or b.v[k]["copy_type"] or not b.v[k]["ty"] == e["type"] == "std::string::String"):
        return
    decl = only(d for d in b.d.hir["initializer"] if d[4] == b.owner and list(d[:2]) == b.site(i)["span"])
    if not decl:
        return
    for t, dst in anchors(b, k):
        m = t.m
        if (not dot(b, i, m) or not destination(b, k, t, decl) or m.lane
                or m.symbols != (dst, "") or m.binding.name != dst
                or b.d.by_definition.get((b.body, m.binding.start, m.binding.stop)) != m.binding
                or (m.binding.start, m.binding.stop) not in b.d.tokens[m.handle]):
            continue
        got = say(b, i, t, quote(dst + " now owns a String."), quote(dst + " owns a String."))
        if agreement(t, got) != cue:
            continue
        for s in b.overlays[1, k]:
            a = s.m
            if (a.role != "arrow" or a.lane or a.line != a.end or a.symbols != (name, dst)
                    or a.endpoints != (h, m.handle) or not on_site(b, i, a)
                    or column(b, l, a, 0, field=True) != name or column(b, k, a, 1) != dst):
                continue
            value = say(b, i, s, quote(f"{dst} receives the value returned by {name}."),
                        quote(f"{dst} gets {name}’s result."))
            if agreement(s, value) == cue:
                yield [value, got]


def once_fields(b):
    for i in b.kind["Assignment"]:
        path = invocation(b, i)
        if not path:
            continue
        j, l, c, sent, via = path
        reading = only(labels(b, j, l, c))
        if not reading:
            continue
        name, handle, cue, text, losses = reading
        pair = edges(b, j, l, c, name, handle, cue, text)
        if not pair:
            continue
        ids = [j, i, sent]
        refs = [*losses, *pair]
        record(b, ids, refs, "callable moved from a named field into the invocation", [*via, c.result])
        received = only(result(b, c.result, l, name, handle, cue))
        if received:
            record(b, [c.result], [*refs, *received], "result of an invoked field stored in a binding", [*via, *ids])
