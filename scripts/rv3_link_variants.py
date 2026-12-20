"""A named enum, possibly in a tuple, opened by a pattern.

Match the discriminant and the selected projection, the binding and
its input arrow. A non-Copy field also needs the loss of the whole
source value. The loss can be on the parent column of a tuple field.
"""
from rv3_borrows import erased
from rv3_contact import anchors, column, field_at, qualifier, ref_kind
from rv3_inventory import loc
from rv3_link_branch_ends import decision
from rv3_link_payloads import agreement
from rv3_literals import pattern_row
from rv3_observe import LEND, WRITERS, only, quote
from rv3_products import field_of
from rv3_transfers import noncopy, payload, tuple_fields, using


def disjoint(a, b):
    for x, y in zip(a, b):
        if x != y:
            return (isinstance(x, dict) and isinstance(y, dict) and "field" in x and "field" in y
                    and x["field"] != y["field"])
    return False


def unchanged(b, discriminant, n):
    """Keep the tested value on all histories of this read.

    Consuming an earlier sibling field in the same pattern is valid.
    Overwriting the container or this field is not.
    """
    start = tuple(b.events[discriminant]["at"])
    source = b.events[n]["place"]
    todo = [tuple(b.events[n]["at"])]
    seen = set()
    reached = False
    while todo:
        k, i = point = todo.pop()
        if point in seen:
            continue
        seen.add(point)
        prev = [(k, i-1)] if i else b.pred.get(point)
        if not prev or point == (0, 0):
            return False
        for pt in prev:
            if pt == start:
                reached = True
                continue
            for j in b.at.get(loc(pt), ()):
                e = b.events[j]
                p = e["place"]
                if p["local"] != source["local"] or disjoint(p["projection"], source["projection"]):
                    continue
                if (e["k"] in WRITERS or e["k"] in ("Move", "DropSite", "ScopeEnd")
                        or e["k"] in LEND and e["kind"] != "Shared"):
                    return False
            todo.append(pt)
    return reached


def details(b, n, owner):
    """Resolve each field number against the enum of this exact binding."""
    read = b.events[n]
    p = read["place"]
    steps = p["projection"]
    pos = only(k for k, step in enumerate(steps) if isinstance(step, dict) and "downcast" in step)
    if (pos is None or pos + 1 >= len(steps) or not isinstance(steps[pos + 1], dict)
            or "field" not in steps[pos + 1] or owner.local != p["local"] or owner.body != b.body):
        return
    prefix = tuple(x["field"] for x in steps[:pos] if isinstance(x, dict) and "field" in x)
    if len(prefix) != pos:
        return
    idx, field = steps[pos]["downcast"], steps[pos + 1]["field"]
    key = (owner.start, owner.stop, owner.line, owner.line, b.owner, ":" + "".join(f"{x}." for x in prefix))
    cases = [x[6:] for x in b.d.hir["case"] if x[:6] == key]
    shape = only(x for x in cases if x[0] == idx)
    if not shape or not 0 <= field < shape[2]:
        return
    _, tag, arity, destructor = shape
    member = only(x[8] for x in b.d.hir["payload"] if x[:8] == (*key, idx, field))
    if member is None or isinstance(member, int) and member != field or destructor and noncopy(read):
        return
    if len(cases) == 1:
        # An irrefutable, single-variant enum needs no SwitchInt.
        container = dict(local=owner.local, projection=steps[:pos])
        if idx != 0 or any(b.events[j].get("op") == "Discriminant"
                           and b.events[j]["input"] == container for j in b.kind["Assignment"]):
            return
        via = []
    else:
        data = payload(b, n)
        if not data:
            return
        case, start, variant, number, _ = data
        checked = decision(b, *case[2:4])
        variants = b.events[case[4]]["variants"]
        if (not checked or checked[0] != case or not unchanged(b, case[4], n)
                or len(cases) != len(variants)
                or sorted(cases) != sorted((v["index"], v["name"], v["arity"], int(v["destructor"]))
                                           for v in variants)
                or (start, number, case[1], variant["arity"], variant["destructor"])
                != (pos, field, tag, arity, bool(destructor))):
            return
        via = checked[1]
    return prefix, member, tag, arity, steps[pos + 2:], via


def selected(b, n, owner):
    data = details(b, n, owner)
    if not data:
        return
    prefix, member, tag, arity, rest, via = data
    read = b.events[n]
    ty = b.v[owner.local]["ty"]
    fields = []
    for k, index in enumerate(prefix):
        spelling = field_at(b.d.members[owner], prefix[:k+1])
        if not spelling:
            return
        fields.append(spelling)
        pair = tuple_fields(ty)
        ty = pair[index] if pair and index in (0, 1) else ""
    fields.append(str(member))
    if ty.startswith("std::option::Option<") and ty.endswith(">"):
        if tag != "Some" or arity != 1 or member != 0:
            return
        part = ty[len("std::option::Option<"):-1]
        desc = "the String in " if part == "std::string::String" else "the Some part of "
        if rest:
            pair = tuple_fields(part)
            if not pair or rest not in ([{"field": 0}], [{"field": 1}]):
                return
            k = rest[0]["field"]
            fields.append(str(k))
            part = pair[k]
            desc = field_of(desc, str(k))
        if part != erased(read["type"]):
            return
    elif rest:
        return
    elif isinstance(member, str):
        desc = member + " in the " + tag + " variant of "
    elif arity > 1:
        desc = field_of(tag + "(…) in ", str(member))
    elif tag == "Some" and read["type"] == "std::string::String":
        desc = "the String in "
    else:
        desc = "the " + tag + " part of "
    if fields == read["fields"]:
        return prefix, desc, via


def binding(b, i, n):
    """One pattern binding may have distinct inputs in two alternatives."""
    q, e = b.events[i], b.events[n]
    l = q["place"]["local"]
    v = b.v[l]
    pat = v.get("pattern")
    entry = only(v.get("names", ()))
    if (not pat or not v["user"] or v["guard_ref"] or q["place"]["projection"]
            or not entry or entry["place"] != q["place"] or v["source"] != entry["source"]
            or v["copy_type"] != e["copy_type"] or v["ty"] != erased(e["type"])
            or v["ty"] != erased(q["type"]) or b.site(i) != b.site(n)
            or any(x["macros"] or x["span"] != x["callsite"] for x in (v["source"], pat, b.site(n)))):
        return
    first, last = pat["span"]
    kind = ("ref" if v["immutable_ref"] else "mutref") if v["ref"] else "value"
    for a, z in (v["source"]["span"], b.site(n)["span"]):
        if not first <= a < z <= last:
            return
        token = only(h for h in b.d.hir["definition"] if h[4] == b.owner and h[:2] == (a, z))
        if not token or token[-1] != entry["name"] or not only(
                h for h in b.d.hir["binding"] if h[:2] == (a, z) and h[4:] == (entry["name"], kind)):
            return
    return v


def report(b, n, t, dst, src, kind):
    if b.events[n]["k"] == "Copy":
        what = "a copy of " + ("the immutable reference in " if kind else "") + src
    else:
        article = "a mutable reference" if kind else (
            "a String" if b.events[n]["type"] == "std::string::String" else "a value")
        what = article + " moved from " + src
    hit = t.match(quote(dst + " now holds " + what + "."), quote(dst + " gets " + what + "."),
                  context=qualifier(b, n))
    if hit or kind:
        return hit
    if not noncopy(b.events[n]):
        return
    explain = quote(dst + " receives the value moved from " + src + ".")
    brief = "[Ss]" + quote("tore the value moved from " + src + " in " + dst + ".")
    if b.events[n]["type"] == "std::string::String":
        # An adjacent ownership statement can carry the condition.
        # Require the exact pair in both styles.
        pair = t.match([quote(dst + " now owns a String."), explain],
                       [quote(dst + " owns a String."), brief], context=qualifier(b, n))
        if pair:
            return pair
    return t.match(explain, brief, context=qualifier(b, n))


def loss(b, n, owner, src, path):
    for t, name in anchors(b, owner.local):
        m = t.m
        if (m.binding != owner or m.endpoints != (m.handle, None) or m.end != m.line
                or not pattern_row(b, n, m)):
            continue
        brief = "[Tt]" + quote(src[1:]) if src.startswith("the ") else quote(src)
        hit = t.match("[Mm]" + quote("oving " + src + " out means you can’t use " + name + " as a whole."),
                      [brief + quote(" moved out."), quote("You can’t use " + name + " as a whole.")],
                      context=qualifier(b, n))
        prefix = agreement(t, hit)
        if path == "On this path, " and not m.lane:
            continue
        if prefix == path or prefix == "" and m.lane:
            return hit


def alternatives(b, i, n, v):
    """Separate receipts for the alternative fields of one binding."""
    if not noncopy(b.events[n]) or v["ref"]:
        return
    dest = b.events[i]["place"]["local"]
    source = b.events[n]["place"]["local"]
    for t, name in anchors(b, source):
        m = t.m
        if m.endpoints != (m.handle, None) or m.line != m.end or not pattern_row(b, n, m):
            continue
        group = selected(b, n, m.binding)
        if not group or group[0]:
            continue
        src = group[1] + name
        for u, dst in anchors(b, dest):
            dot = u.m
            if (dot.line != dot.end or dot.endpoints != (dot.handle, None) or not pattern_row(b, i, dot)
                    or [dot.binding.start, dot.binding.stop] != v["source"]["span"]):
                continue
            what = "the value moved from " + src
            sent = t.match("[Tt]" + quote("his provides " + what + " for " + dst + "."),
                           "[Tt]" + quote(what[1:] + " supplies " + dst + "."), context=qualifier(b, n))
            path = agreement(t, sent)
            if not path or path == "On this path, ":
                continue
            received = report(b, n, u, dst, src, None)
            if agreement(u, received) != path:
                continue
            effect = loss(b, n, m.binding, src, path)
            if effect and effect[0] == t.target:
                b.record([i, n], [sent, received, effect], "paired field receipts in pattern", via=group[2])
                return


def transfer(b, i, n, v):
    source = b.events[n]["place"]["local"]
    target = b.events[i]["place"]["local"]
    kind = ref_kind(v)
    moved = noncopy(b.events[n])
    if not moved and not (b.events[n]["k"] == "Copy" and v["copy_type"] and not b.events[n]["move_out"]):
        return
    if kind and (kind == "mutable") != bool(moved):
        return
    action = "[Mm]ove" if moved else "[Cc]opy"
    for a in b.overlays[1, target]:
        m = a.m
        if (m.role != "arrow" or m.line != m.end or not pattern_row(b, n, m)
                or not column(b, target, m, 1)):
            continue
        owner = b.binding(m, m.endpoints[0])
        group = owner and selected(b, n, owner)
        if not group:
            continue
        prefix, desc, via = group
        origin = column(b, source, m, 0, field=bool(prefix))
        if not origin or origin != m.symbols[0].partition("@")[0]:
            continue
        if prefix:
            members = b.d.members[owner]
            if not origin.endswith("." + members[prefix]):
                continue
        src = desc + origin
        for t, dst in anchors(b, target):
            dot = t.m
            if (dot.handle != m.endpoints[1] or dot.endpoints != (dot.handle, None) or dot.line != dot.end
                    or dot.binding != b.binding(m, dot.handle) or dot.column != m.symbols[1].partition("@")[0]
                    or [dot.binding.start, dot.binding.stop] != v["source"]["span"] or not pattern_row(b, i, dot)):
                continue
            part = "the " + kind + " reference in " if kind else ""
            tail = quote(src + " to " + dst + ".")
            hit = a.match(action + " from " + part + tail, action + " from " + tail, context=qualifier(b, n))
            path = agreement(a, hit)
            if path is None or path == "On this path, " and not (m.lane or moved):
                continue
            received = report(b, n, t, dst, src, kind)
            if agreement(t, received) != path:
                continue
            refs = [hit, received]
            if moved:
                effect = loss(b, n, owner, src, path)
                if not effect:
                    continue
                refs.append(effect)
            b.record([i, n], refs, "selected field into pattern binding", via=via)
            return
    alternatives(b, i, n, v)


def variants(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or not any("downcast" in x for x in b.events[n]["place"]["projection"]):
            continue
        v = binding(b, i, n)
        if v:
            transfer(b, i, n, v)
