"""A binding that takes a field of an unnamed call result.

Check the successful return, then the discriminant of that exact value,
the projection read on the selected path and the actual HIR binding.
The reference inside Some can itself be copied or moved.
"""
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import anchors, column, lane, on_site, qualifier, ref_kind
from rv3_link_branch_ends import decision
from rv3_literals import location, pattern_row
from rv3_observe import only, quote
from rv3_transfers import noncopy, payload, using


def receiving(b, i, n):
    q, read = b.events[i], b.events[n]
    slot = q["place"]
    l = slot["local"]
    v = b.v[l]
    source = only(v.get("names", ()))
    pat = v.get("pattern")
    x, y = b.site(i)["span"]
    if (slot["projection"] or not source or source["place"] != slot
            or not pat or not v["user"] or b.site(i)["macros"] or pat["macros"]
            or b.site(n)["span"] != [x, y] or v["source"]["span"] != source["source"]["span"]
            or v["copy_type"] != read["copy_type"]
            or not (noncopy(read) or read["k"] == "Copy" and read["copy_type"] and not read["move_out"])
            or erased(read["type"]) != v["ty"] or erased(q["type"]) != v["ty"]):
        return
    a, z = pat["span"]
    start, stop = source["source"]["span"]
    # A later reassignment is not another initialization in this pattern.
    if only(j for j in b.defs[l] if b.events[j]["place"] == slot
            and a <= b.site(j)["span"][0] < b.site(j)["span"][1] <= z) != i:
        return
    binding = only(row for row in b.d.hir["binding"] if row[4] == source["name"]
                   and a <= start <= row[0] < row[1] == stop <= z)
    if binding:
        return binding, (a, z), v


def returned(b, n):
    l = b.events[n]["place"]["local"]
    if not b.scratch(l):
        return
    j = only(b.defs[l])
    if j is None or b.events[j]["k"] != "CallResult":
        return
    c = call(b, j)
    if (c and c.written and c.result == j and c.block.get("call_source") == "Normal"
            and not c.site["macros"] and c.target() in c.names()
            and list(c.written[:2]) == c.site["span"] == c.site["callsite"] == b.v[l]["source"]["span"]
            and b.events[j]["place"] == dict(local=l, projection=[])
            and erased(b.events[j]["type"]) == b.v[l]["ty"]):
        return c


def source_pattern(b, pat, span):
    a, z = span
    u, w = pat
    direct = only(r for r in b.d.hir["initializer"] if r[4] == b.owner
                  and r[:2] == span and r[10:12] == pat)
    test = only(r for r in b.d.hir["test"] if r[4] == b.owner
                and r[6:8] == pat and r[10:12] == span)
    arm = only(r for (owner, _), r in b.d.legs.items() if owner == b.owner and r[-1] == "match"
               and r[8:10] == pat and r[4] < a < z < u < w < r[0])
    return sum(bool(v) for v in (direct, test, arm)) == 1


def selection(b, c, n):
    read = b.events[n]
    data = payload(b, n)
    if not data:
        return
    case, pos, variant, field, rest = data
    checked = decision(b, *case[2:4])
    if (pos or rest or field != 0 or variant["arity"] != 1 or read["fields"] != ["0"]
            or not checked or checked[0] != case or not b.reaches(c.result, case[4])
            or not b.reaches(c.result, n)):
        return
    ty = b.v[read["place"]["local"]]["ty"]
    if ty.startswith("std::option::Option<") and (
            case[1] != "Some" or ty != "std::option::Option<" + erased(read["type"]) + ">"):
        return
    return case[1], checked[1]


def agreement(t, hit):
    if hit:
        a, b = (seq[k] for seq, (k, _) in zip(t.words, hit[1:], strict=True))
        if a[0] == b[0] and t.words[0].count(a) == t.words[1].count(b) == 1:
            return a[0]


def returned_arrow(b, n, a, t, name, fn):
    m = a.m
    k = t.m.binding.local
    if (m.role != "arrow" or m.endpoints[1] != t.m.handle or column(b, k, m, 1) != name
            or m.line != m.end or m.line != t.m.line or m.lane != t.m.lane
            or not lane(b, n, m) and not pattern_row(b, n, m)):
        return False
    if m.endpoints[0] is None:
        c = returned(b, n)
        return c and m.symbols[0] in (fn, c.target()) and fn in c.names()
    l = b.events[n]["place"]["local"]
    return location(b, a, l, 0) and b.binding(m, m.endpoints[0]) == b.d.temp_bindings[m.endpoints[0]]


def description(b, n, tag):
    l = b.events[n]["place"]["local"]
    if b.v[l]["ty"] == "std::option::Option<std::string::String>" and tag == "Some":
        return "the String in "
    return "the " + tag + " part of "


def receipt(b, n, t, name, tag, kind, fn):
    copied = b.events[n]["k"] == "Copy"
    noun = kind + " reference" if kind else "value"
    form = "copied" if copied else "moved"
    tail = f" the {noun} {form} from the {tag} payload of {fn}’s result."
    if copied and not kind:
        tail = f" a copy from the {tag} payload of {fn}’s result."
    ctx = qualifier(b, n)
    dot = t.match(quote(name + " now holds" + tail), quote(name + " gets" + tail), context=ctx)
    path = agreement(t, dot)
    if path is None:
        desc = description(b, n, tag) + "the result of " + fn
        dot = t.match(quote(f"{name} receives {desc}."), "[Ss]" + quote(f"tore {desc} in {name}."), context=ctx)
        if (path := agreement(t, dot)) is None:
            return
    if path.startswith("In the ") and path != f"In the {tag} arm, ":
        return
    k = t.m.binding.local
    for a in b.overlays[1, k]:
        if not returned_arrow(b, n, a, t, name, fn):
            continue
        verb = "a copy" if copied else "ownership"
        action = "[Cc]opy" if copied else "[Mm]ove"
        arrow = a.match(quote(f"{name} receives {verb} of the payload from {fn}’s result."),
                        action + quote(f" from the payload in {fn}’s result to {name}."), context=ctx)
        if not arrow:
            effect = quote(description(b, n, tag) + fn + "’s result to " + name + ".")
            explicit = "[Tt]his copies " if copied else "[Tt]his moves "
            arrow = a.match(explicit + effect, action + " from " + effect, context=ctx)
        prefix = agreement(a, arrow)
        if prefix == path or not path and prefix == f"In the {tag} arm, ":
            return [dot, arrow]


def declaration_end(b, i, c, m):
    """In a multiline let-else the binding starts after the diverging block."""
    decl = b.d.decls.get(m.binding)
    if not decl or decl[2] == decl[3] or decl[3] != m.line or not lane(b, i, m):
        return
    pattern = b.v[m.binding.local]["pattern"]
    init = only(r for r in b.d.hir["initializer"] if r[4] == b.owner and r[6:10] == decl
                and r[10:12] == tuple(pattern["span"]) and r[:2] == c.written[:2])
    fail = init and only(r for r in b.d.hir["failure"] if r[4:] == init[4:])
    if (fail and decl[0] <= init[10] < init[11] <= init[0] < init[1] <= fail[0] < fail[1] <= decl[1]
            and fail[3] == m.line):
        return "end of let-else declaration"


def dots(b, i, binding, c):
    l = b.events[i]["place"]["local"]
    for t, name in anchors(b, l):
        m = t.m
        if (m.endpoints == (m.handle, None) and m.end == m.line
                and (pattern_row(b, i, m) or declaration_end(b, i, c, m))
                and (m.binding.start, m.binding.stop) == binding[:2]):
            yield t, name


def shared_next_item(b, c, n, t, name, fn):
    """The condition on a split receipt belongs to its first sentence.
    A shared column must link this very definition in the code panel.
    The arrow and dot describe transferring the item on Some. They do
    not independently describe the result on an exhausting call.
    """
    from rv3_paths import cycle, named_next, next_pair, outcomes
    m = t.m
    key = m.binding
    pos = b.body, key.start, key.stop
    if (c.block.get("lang") != "IteratorNext" or key.line != m.line
            or b.d.shared.get((m.handle, m.line)) != key
            or (key.start, key.stop) not in b.d.tokens[m.handle]
            or only(b.d.equivalent[pos]) != key or b.d.by_definition.get(pos) != key
            or not any(k.body == b.body and k.name == key.name and k.local != key.local
                       for k in b.d.declared[m.handle])
            or not only(r for r in b.d.hir["definition"] if r[4] == b.body
                        and r[:4] == (key.start, key.stop, m.line, m.line) and r[-1] == key.name)):
        return
    bb = b.events[n]["at"][0]
    cases = outcomes(b, bb)
    item = only(row for row in cases if row[:2] == ("variant", "Some"))
    receiver = item and named_next(b, item)
    if (not receiver or receiver[2] != c.result or not cycle(b, bb)
            or not cycle(b, item[2]) or not on_site(b, c.result, m)):
        return

    def selected(mark, seq, start, width):
        if len(seq) != width or not qualifier(b, n)(mark, seq, start, width):
            return False
        prefix = seq[0][0]
        if len(cases) == 1:
            return prefix == "On each pass, "
        return len(cases) == 2 and next_pair(b, cases, prefix)

    source = "the Some part of the result of " + fn
    item = quote("move from the Some part of " + fn + "’s result.")
    dot = t.match([item, quote(name + " now holds a mutable reference."), quote(name + " receives " + source + ".")],
                  [item, quote(name + " gets a mutable reference."), quote("Store " + source + " in " + name + ".")],
                  context=selected)
    path = agreement(t, dot)
    if not path:
        return
    arrow = only(a for a in b.overlays[1, key.local]
                 if a.m.endpoints[0] is None and returned_arrow(b, n, a, t, name, fn))
    if arrow:
        hit = arrow.match(quote(name + " receives ownership of the payload from " + fn + "’s result."),
                          quote("move from the payload in " + fn + "’s result to " + name + "."), context=selected)
        if agreement(arrow, hit) == path:
            return [dot, hit]


def returned_payloads(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or len(b.events[n]["place"]["projection"]) != 2:
            continue
        c = returned(b, n)
        if not c:
            continue
        dst = receiving(b, i, n)
        selected = selection(b, c, n)
        if (not dst or not selected or not source_pattern(b, dst[1], c.written[:2])
                or b.site(i)["span"] != dst[2]["source"]["span"]):
            continue
        binding, _, v = dst
        tag, steps = selected
        for t, name in dots(b, i, binding, c):
            for fn in c.names():
                cites = receipt(b, n, t, name, tag, ref_kind(v), fn)
                if not cites and tag == "Some" and ref_kind(v) == "mutable" and not v["copy_type"]:
                    split = shared_next_item(b, c, n, t, name, fn)
                    if split:
                        b.record([i, n], split, "next item moved into distinct pattern binding", via=[c.result, *steps])
                        break
                if not cites:
                    continue
                rows = [i, n]
                # A drawn temporary has its own result row. Only the
                # direct glyph-to-binding arrow states the return here.
                if (b.by_target[cites[1][0]].m.endpoints[0] is None
                        and on_site(b, c.result, t.m) and not b.reasons[c.result]):
                    rows.append(c.result)
                verb = "copied" if v["copy_type"] else "moved"
                b.record(rows, cites, "returned payload " + verb + " to pattern binding",
                         rows={t.m.line: "end of let-else declaration"},
                         via=steps if c.result in rows else [c.result, *steps])
                break
