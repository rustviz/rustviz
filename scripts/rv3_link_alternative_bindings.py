"""One local with a separate transfer for each written alternative.

A tuple projection can repeat in two alternatives. Neither the order
of the dots nor the order of the basic blocks identifies an occurrence.
"""
from rv3_contact import anchors, resolved_use
from rv3_literals import pattern_row
from rv3_observe import only
from rv3_or_choices import choice, tuple_path
from rv3_transfers import noncopy, payload


def scrutinee(b, c, l):
    d = b.d
    area = c.start, c.stop
    arm = only(r for r in d.hir["leg"] if r[4] == b.owner and r[11:13] == area
               and r[-1] == "match" and r[6] == 0)
    test = only(r for r in d.hir["test"] if r[4] == b.owner and r[6:8] == area)
    if bool(arm) == bool(test):
        return
    name = b.root(l)
    if not name or not b.v[l]["user"] or b.v[l]["ref"]:
        return
    use = only(r for r in d.hir["use"] if r[4] == b.owner and r[-1] == name
               and (arm[7] <= r[0] < r[1] <= c.start if arm else r[:2] == test[10:12]))
    if (not use or d.source[slice(*use[:2])].decode() != name
            or not resolved_use(b, l, list(use[:2]), True)
            or not only(r for r in d.hir["definition"] if r[4] == b.owner and r[-1] == name
                        and r[:2] == use[5:7])):
        return
    if arm and (d.source[arm[7]:use[0]].strip() != b"match" or d.source[use[1]:c.start].strip() != b"{"):
        return
    return only((h, key, arm) for h, key in b.addressed.items() if key.local == l and key.body == b.body
                and d.columns[h] == name and (key.start, key.stop) == use[5:7]
                and {use[:2], use[5:7]} <= d.tokens[h])


def branch(b, c, src, part):
    h, key, arm = src
    v = b.v[c.local]
    e = b.events[c.read]
    copy = e["k"] == "Copy" and e["copy_type"] and not e["move_out"]
    if (not (copy or noncopy(e)) or copy != v["copy_type"] or v["ref"] or v["ty"] != e["type"]
            or e["place"]["local"] != key.local or b.site(c.write)["lowering"]):
        return
    span = tuple(b.site(c.write)["span"])
    if not (part[8] <= span[0] < span[1] <= part[9] and only(r for r in b.d.hir["binding"]
            if r[:2] == span and r[4:6] == (c.name, "value"))):
        return
    typ = b.v[key.local]["ty"]
    path = tuple_path(e)
    if path and typ.startswith("("):
        field = ".".join(e["fields"])
        if (path[0] >= b.v[key.local].get("product_fields", 0) or not only(r for r in b.d.hir["member"]
                if r[:2] == (key.start, key.stop) and r[4] == b.owner and str(r[5]) == str(r[6]) == field)):
            return
        name = key.name+"."+field
    else:
        info = payload(b, c.read)
        if (not info or not arm or not copy or not typ.startswith("std::result::Result<")
                or e["fields"] != ["0"]):
            return
        case, pos, variant, field, tail = info
        title = case[1]
        if (pos or field or tail or variant["arity"] != 1 or title not in ("Ok", "Err")
                or b.d.source[part[8]:part[9]].decode() != f"{title}({c.name})"):
            return
        name = f"the {title} part of {key.name}"
    return ("a copy of " if copy else "the value moved from ") + name


def exact(t, cue, explain, brief):
    positions = []
    for words, body in zip(t.words, (explain, brief), strict=True):
        p = only(i for i, phrase in enumerate(words) if phrase == (cue, body))
        if p is None:
            return
        positions.append([p, 1])
    return t.target, *positions


def dots(b, local, choices):
    for t, name in anchors(b, local):
        m = t.m
        if (not m.hit or m.line != m.end or m.endpoints != (m.handle, None) or not b.d.on_branch(m)
                or m.symbols[0].split("@")[0] != name or m.symbols[1]
                or not all(pattern_row(b, c.write, m) for c in choices)):
            continue
        yield t


def readings(b, l):
    group = [choice(b, i) for i in b.defs[l]]
    if len(group) < 2 or not all(group):
        return
    group.sort(key=lambda c: b.site(c.write)["span"])
    first = group[0]
    area = first.start, first.stop
    parts = sorted(r for r in b.d.hir["or_part"] if r[0] == b.owner and r[4:6] == area)
    if (len(parts) != len(group) or tuple(b.v[l]["pattern"]["span"]) != area
            or b.v[l]["source"] != b.site(first.write)
            or any((c.start, c.stop) != area or c.local != l or c.name != first.name for c in group)):
        return
    root = b.events[first.read]["place"]["local"]
    src = scrutinee(b, first, root)
    dot = only(t for t in dots(b, l, group) if not t.m.lane and t.m.column == first.name)
    if not src or not dot:
        return
    # "With the first pattern" cannot identify guard success. A
    # guarded arm also uses the binding on its no-transfer path.
    # Require a bare match arrow even if a guard record is lost.
    arm = src[2]
    if (any(g[4] == b.owner and (g[7:9] == area or arm and g[4:7] == arm[4:7])
            for g in b.d.hir["guard"])
            or arm and b.d.source[arm[12]:arm[0]].strip() != b"=>"):
        return
    key = dot.m.binding
    spans = {tuple(b.site(c.write)["span"]) for c in group}
    if (len(spans) != len(group) or not spans <= b.d.tokens[dot.m.handle]
            or (key.start, key.stop) != tuple(b.site(first.write)["span"])):
        return
    texts = [branch(b, c, src, p) for c, p in zip(group, parts, strict=True)]
    if not all(texts):
        return
    hits = [exact(dot, c.prefix, f"{c.name} receives {what}.", f"store {what} in {c.name}.")
            for c, what in zip(group, texts, strict=True)]
    if not all(hits):
        return
    for c, what, hit in zip(group, texts, hits, strict=True):
        if tuple_path(b.events[c.read]) and texts.count(what) == 1:
            yield [c.write], [hit], [c.read]
            continue
        h, _, arm = src
        lane = f"{arm[5]}.{arm[6]}" if arm and payload(b, c.read) else ""
        left = only(t for t in dots(b, root, group) if t.m.handle == h and t.m.lane == lane)
        if left and (supplied := exact(left, c.prefix, f"this provides {what} for {c.name}.",
                                       f"{what} supplies {c.name}.")):
            yield [c.write, c.read], [hit, supplied], []


def alternative_bindings(b):
    if not any(r[0] == b.owner for r in b.d.hir["or_part"]):
        return
    for l in list(b.defs):
        for ids, hits, via in readings(b, l):
            b.record(ids, hits, "written alternative of a shared pattern binding", via=via)
