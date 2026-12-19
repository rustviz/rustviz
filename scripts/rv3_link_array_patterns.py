"""An array pattern consumes specific elements and leaves no whole use.

The arrow, fresh binding and interval on the source must agree. Include
earlier moves only along the same straight-line MIR path. The interval
can summarize several disjoint moves, each with its own transfer arrow.
"""
import re

from rv3_contact import column, field_at, on_site, resolved_use
from rv3_link_updates import dot
from rv3_observe import only, quote
from rv3_paths import outcomes, written_row
from rv3_transfers import noncopy, read_phrase, using


def coordinates(e, length):
    step = e["place"]["projection"][-1]
    if not isinstance(step, dict):
        return
    if index := step.get("constant_index"):
        k = index["offset"]
        if 0 <= k < length and step == {"constant_index": dict(offset=k, min_length=length, from_end=False)}:
            return [k]


def shape(b, n):
    e = b.events[n]
    p = e["place"]
    l, steps = p["local"], p["projection"]
    if (not b.root(l) or not steps or len(steps) > 2 or not noncopy(e) or e["op"] != "Use"
            or b.body != b.owner or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]
            or outcomes(b, e["at"][0])):
        return
    ty = b.v[l]["ty"]
    member = None
    prefix = steps[:-1]
    if prefix and prefix != ["deref"]:
        if (not isinstance(prefix[0], dict) or set(prefix[0]) != {"field"} or len(e["fields"]) != 1
                or not e["fields"][0] or not 0 <= prefix[0]["field"] < (b.v[l].get("product_fields") or 0)
                or not isinstance(steps[-1], dict) or not (idx := steps[-1].get("constant_index"))):
            return
        # A fixed, complete pattern below also verifies the field length.
        member = e["fields"][0]
        length = idx["min_length"]
    else:
        if prefix:
            if not ty.startswith("std::boxed::Box<") or not ty.endswith(">"):
                return
            ty = ty[len("std::boxed::Box<"):-1]
        array = re.fullmatch(r"\[(.+); (\d+)\]", ty)
        if not array or e["fields"]:
            return
        length = int(array[2])
    if not (offsets := coordinates(e, length)):
        return
    if not member and e["type"] != array[1]:
        return
    return l, prefix, member, length, offsets


def pattern(b, i, n, length, offsets, member):
    w = b.events[i]
    k = w["place"]["local"]
    site = b.site(n)
    row = written_row(b, n)
    span = tuple(site["span"])
    if (not b.root(k) or not b.v[k]["user"] or w["place"]["projection"] or w["type"] != b.events[n]["type"] or w["successor"]
            or b.v[k]["copy_type"] or b.v[k]["ty"] != w["type"] or only(b.defs[k]) != i
            or b.site(i) != site or site["span"] != site["callsite"] or site["macros"] or site["lowering"]
            or not only(h for h in b.d.hir["binding"] if h[:4] == (*span, row, row)
                        and h[4:6] == (b.root(k), "value"))):
        return
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[2:4] == h[8:10] == (row, row)
                and h[10] < span[0] < span[1] < h[11] < h[0])
    if not init:
        return
    d = b.d
    text = d.source[init[10]:init[11]].decode()
    if not text.startswith("[") or not text.endswith("]"):
        return
    items = [p.strip() for p in text[1:-1].split(",")]
    if (not all(re.fullmatch(r"\w+|\.\.", p) for p in items)
            or sum(".." in p for p in items) > 1 or member and ".." in text):
        return
    size = length - len(items) + 1
    if size < 1 or ".." not in text and size != 1:
        return
    pos = only(j for j, v in enumerate(items) if v == b.root(k))
    if pos is None:
        return
    start = pos + (size - 1 if ".." in items[:pos] else 0)
    if [start] != offsets:
        return
    return init, k


def operand(b, m, init, l, prefix, member):
    d = b.d
    h = m.endpoints[0]
    key = b.binding(m, h)
    name = column(b, l, m, 0, field=True)
    root = b.root(l)
    label = root + "." + member if member else column(b, l, m, 0)
    stem, _, field = m.symbols[0].partition(".")
    if (not key or not label or name != label or stem.partition("@")[0] != label.split(".")[0]
            or field != (member or "")
            or d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    use = only(x for x in d.hir["use"] if x[4] == b.owner and init[0] <= x[0] < x[1] <= init[1])
    if (not use or use[5:7] != (key.start, key.stop) or use[-1] != root
            or not resolved_use(b, l, list(use[:2]), True)):
        return
    tag = only(z for z, col in d.columns.items() if col == label.split(".")[0] and b.binding(m, z) == key)
    if not tag or not {use[:2], (key.start, key.stop)} <= d.tokens[tag]:
        return
    if member:
        if (field_at(d.members[key], (prefix[0]["field"],)) != member
                or not only(x for x in d.hir["field"] if x[4] == b.owner and x[:2] == init[:2]
                            and x[6:8] == use[:2] and x[-1] == member)
                or (use[1] + 1, init[1]) not in d.tokens[h]):
            return
    written = root + "." + member if member else ("*" if prefix else "") + root
    if d.source[init[0]:init[1]].decode() == written:
        return label, "(*" + label + ")" if prefix == ["deref"] else label


def history(b, n, l, prefix, length):
    row = written_row(b, n)
    bb = b.events[n]["at"][0]
    slots, via, times = [], [], []
    # A second write on the same displayed row could already have
    # restored the whole-use right by the start of the next interval.
    changes = [j for j in b.defs[l] + b.users[l]
               if b.events[j]["k"] in ("Assignment", "CallResult", "DropSite", "ScopeEnd")]
    if any(written_row(b, j) == row for j in changes):
        return
    for j in b.users[l]:
        e = b.events[j]
        p = e["place"]["projection"]
        if e["k"] != "Move" or p[:len(prefix)] != prefix:
            continue
        if len(p) != len(prefix) + 1 or not noncopy(e) or e["at"][0] != bb:
            return
        if written_row(b, j) > row:
            if e["at"] <= b.events[n]["at"]:
                return
            continue
        if (written_row(b, j) < row and e["at"] >= b.events[n]["at"]
                or not (items := coordinates(e, length))):
            return
        times.append(e["at"])
        slots.extend(items)
        via.append(j)
    if (n not in via or len(set(slots)) != len(slots)
            or any(min(times) <= b.events[j]["at"] <= max(times) for j in changes)):
        return
    return sorted(slots), via


def loss(b, n, m, l, name, base, slots):
    items = [f"{base}[{i}]" for i in slots]
    if len(items) == 1:
        left = [items[0] + " was moved out, so you can’t use " + name + " as a whole."]
        subject = items[0]
    else:
        subject = (", ".join(items[:-1]) + (", and " if len(items) > 2 else " and ") + items[-1])
        left = [subject + " were moved out.", "You can’t use " + name + " as a whole."]
    right = [subject + " moved out.", "No whole use of " + name + "."]
    handle = m.endpoints[0]
    stroke = only(s for s, _ in b.d.strokes if s.hit and s.handle == handle and s.line == m.line and s.end > m.line)
    if not stroke or stroke.lane:
        return
    t = only(t for t in b.participants[l] if t.m.id == stroke.id)
    if not t:
        return
    q = t.m
    if (q.role == "line" and not q.lane and q.line == m.line and q.end == stroke.end
            and q.handle == handle and q.endpoints == (handle, None) and q.symbols == (m.symbols[0], "")
            and q.binding == b.binding(m, handle) and column(b, l, q, field=True) == name
            and on_site(b, n, q) and q.words == [" ".join(left), " ".join(right)]):
        return t.match(list(map(quote, left)), list(map(quote, right)))


def deliver(b, i, n, info, init, k, slots):
    l, prefix, member, _, offsets = info
    dest = b.root(k)
    span = tuple(b.site(i)["span"])
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.lane or m.line != m.end or not on_site(b, n, m)
                or column(b, k, m, 1) != dest or m.symbols[1].partition("@")[0] != dest):
            continue
        target = b.binding(m, m.endpoints[1])
        if ((target.start, target.stop) != span or span not in b.d.tokens[m.endpoints[1]]
                or b.d.decls.get(target) != init[6:10] or not (origin := operand(b, m, init, l, prefix, member))):
            continue
        name, base = origin
        src = f"{base}[{offsets[0]}]"
        words = f"Move from {src} to {dest}."
        if m.words != [words, words] or not (arrow := t.match(quote(words), quote(words))):
            continue
        post = loss(b, n, m, l, name, base, slots)
        if not post:
            continue
        desc = read_phrase(b, n, src)
        for u in b.participants[k]:
            q = u.m
            if (q.handle != m.endpoints[1] or q.binding != target or q.symbols != (m.symbols[1], "")
                    or q.lane or not dot(b, i, q) or column(b, k, q) != dest):
                continue
            full = dest + " now holds " + desc + "."
            brief = dest + " gets " + desc + "."
            if not all(sum(text == w for _, text in seq) == 1 for seq, w in zip(u.words, (full, brief), strict=True)):
                continue
            hit = u.match(quote(full), quote(brief), context=lambda _, seq, a, size: not seq[a][0])
            if hit:
                yield [arrow, post, hit]


def array_patterns(b):
    for i in b.kind["Assignment"]:
        n = using(b, i)
        if n is None or b.rows[n]["rule"] or b.reasons[n] or not (info := shape(b, n)):
            continue
        l, prefix, member, length, offsets = info
        item = pattern(b, i, n, length, offsets, member)
        seen = item and history(b, n, l, prefix, length)
        if not seen:
            continue
        slots, via = seen
        proof = only(deliver(b, i, n, info, *item, slots))
        if proof:
            # The ordinary transfer reader covers direct array receipts.
            keys = [n, i] if prefix and not b.rows[i]["rule"] and not b.reasons[i] else [n]
            b.record(keys, proof, "array pattern move and exact loss of whole use",
                     via=[j for j in [i, *via] if j not in keys])
