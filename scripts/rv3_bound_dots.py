"""Resolve previously unbound dots on axes reused across definitions.

Require a link to one exact HIR definition, and either a resolved use
on that same MIR local or a StorageDead at the HIR scope end. Never
choose a binding by declaration order, proximity or spelling.
"""
from bisect import bisect_right
from collections import Counter, defaultdict
import re

from rv3_inventory import loc


def rows(d):
    names = {n for n, keys in d.bindings.items() if len(keys) > 1}
    if not names:
        return {}
    definitions = defaultdict(list)
    occupants = defaultdict(set)
    for x, y, first, last, owner, _, label in d.hir["definition"]:
        definitions[owner, x, y].append((first, last, str(label)))
        occupants[str(label), first].add((owner, x, y))
    refs = defaultdict(set)
    for a, z, lo, hi, owner, x, y, first, last, label in d.hir["use"]:
        if str(label) in names:
            occupants[str(label), lo].add((owner, x, y))
            if lo == hi:
                refs[owner, x, y].add((a, z, lo, first, last, str(label)))
    by_token = defaultdict(set)
    for h, tokens in d.tokens.items():
        if h in d.columns:
            for span in tokens:
                by_token[span].add(h)
    loops = defaultdict(set)
    for (h, row), key in d.loop_declarations.items():
        if row == key.line:
            loops[key].add(h)

    loci = defaultdict(list)
    for owner, raw in d.bodies.items():
        for e in raw["events"]:
            block = raw["blocks"][e["at"][0]]
            if block["real"] and not block["cleanup"] and not e.get("imaginary"):
                loci[owner, e["place"]["local"]].append((e, raw["sites"][loc(e["at"])]))

    blocks = defaultdict(list)
    for a, z, _, last in d.hir["block"]:
        blocks[z].append((a, last))
    cycles = defaultdict(list)
    for a, z, _, last, owner, *_ in d.hir["cycle"]:
        cycles[owner, z].append((a, last))
    arms = defaultdict(list)
    for (owner, _), leg in d.legs.items():
        arms[owner, leg[1]].append((leg[8], leg[9], leg[3]))

    physical_ends=set()

    def proof(key):
        owner, local = key.body, key.local
        decl = key.start, key.stop
        ident = owner, *decl
        name = key.name
        if (not local or definitions[ident] != [(key.line, key.line, name)]
                or len(d.equivalent[ident]) != 1):
            return
        info = d.bodies[owner]["vars"][local]
        if info["guard_ref"] or len(info.get("names", ())) != 1:
            return
        alias, = info["names"]
        source = alias["source"]
        if (alias["name"] != name or alias["place"] != {"local": local, "projection": []}
                or source["macros"] or source["span"] != source["callsite"]):
            return
        if source["span"] != list(decl):
            # A simple let mut includes the modifier in its debug span.
            # Match this one HIR pattern and the whole identifier.
            x, y = source["span"]
            pat = info.get("pattern")
            # A destructured ref or mutable for-pattern can include
            # the modifier in the MIR span. Require one exact HIR
            # identifier inside this pattern and a store to its slot.
            contained=(info["user"] and not info["arg"] and pat and not pat["macros"]
                       and not source["lowering"] and pat["span"][0]<=x<key.start<key.stop==y<=pat["span"][1]
                       and d.source[key.start:key.stop].decode()==name
                       and [(v[0],v[1]) for v in d.hir["binding"] if x<=v[0]<v[1]<=y]==[decl]
                       and sum(e["k"]=="Assignment" and not e["place"]["projection"]
                               and site["span"]==[x,y] for e,site in loci[owner,local])==1)
            if not contained and (not info["user"] or info["arg"] or source["lowering"] or not pat
                    or pat["lowering"] or pat["macros"] or pat["span"] != pat["callsite"]
                    or pat["span"] != [x, y] or y != key.stop or d.source[x:key.start] != b"mut "
                    or d.hir["editable"].count((*decl, key.line, key.line, 1)) != 1
                    or sum(h[4:6] == (x, y) for h in d.hir["let"]) != 1):
                return
        uses = {(a, z): lo for a, z, lo, first, last, label in refs[ident]
                if first == last == key.line and label == name}
        handles = {h for h in by_token[decl] if key in d.declared[h]}
        for span in uses:
            handles.update(by_token[span])
        handles.update(loops[key])
        if len(handles) != 1:
            return
        h, = handles
        if h in d.chosen or not re.fullmatch(re.escape(name) + r"[₀-₉]*", d.columns.get(h, "")):
            return
        for e, site in loci[owner, local]:
            span = tuple(site["span"])
            # For an input to a formatting macro the printed token may
            # be absent. The resolved HIR use and MIR place must agree.
            if (span in uses and e["k"] in {"Borrow", "Copy", "Move", "ReferenceLastUse", "Reservation"}
                    and bisect_right(d.offs, span[0]) == uses[span]):
                yield h, uses[span]
            # StorageDead can carry the callsite of an entire lowered
            # loop. Use the actual span of the kill and the HIR extent.
            if (e["k"] != "ScopeEnd" or e["place"]["projection"] or site.get("ends_slot") != local
                    or site["macros"] or span[0] + 1 != span[1]):
                continue
            x, y = span
            for a, last in blocks[y] + cycles[owner, y]:
                if a <= key.start < key.stop <= x:
                    physical_ends.add((key,h,last))
                    yield h, last
            for a, z, last in arms[owner, y]:
                if a <= key.start < key.stop <= z:
                    yield h, last

    supported = defaultdict(set)
    for name in names:
        for key in d.bindings[name]:
            for e, site in loci[key.body, key.local]:
                if e["k"] == "ScopeEnd":
                    row = bisect_right(d.offs, site["span"][0])
                    occupants[name, row].add((key.body, key.start, key.stop))
            for h, row in proof(key):
                supported[h, row].add(key)
    result = {}
    for (h, row), keys in supported.items():
        if len(keys) == 1:
            key, = keys
            ident = key.body, key.start, key.stop
            others = occupants[key.name, row] - {ident}
            # Several shadowed locals can die on the same brace. In
            # addition to the exact scope proof, require a unique
            # declaration token on another axis for *every* competitor.
            def elsewhere(other):
                owner,x,y=other
                handles=by_token[x,y]
                if h in handles or len(handles)!=1:
                    return False
                other_h,=handles
                return (len(d.equivalent[other])==1 and all(h not in by_token[u,v]
                            for u,v,*_ in refs[other]) and
                        any((b.body,b.start,b.stop)==other for b in d.declared[other_h]))
            if ident in occupants[key.name,row] and (not others or
                    (key,h,row) in physical_ends and all(elsewhere(q) for q in others)):
                result[h, row] = key
    return result


def conflicting_receivers(d):
    """A call icon and a dot at one point must agree on the receiver.

    A viewer can decline to merge inconsistent marks, leaving a second
    shorter hover available. Keep both observations, but neither is a
    reliable placement for a citation. Only compare glyphs in a common
    coordinate system. Never coalesce unrelated dots with no call.
    """
    groups = defaultdict(list)
    parent = {child: node for node in d.panel.iter() for child in node}

    def transforms(node):
        stack = []
        while node is not None:
            if node.get("transform"):
                stack.append(node.get("transform"))
            node = parent.get(node)
        return tuple(stack)

    for node in d.panel.iter():
        role = node.get("data-rv-kind")
        if role not in ("dot", "call"):
            continue
        tag, x, y = ("use", "x", "y") if role == "call" else ("circle", "cx", "cy")
        glyph = next((e for e in node.iter() if e.tag.rsplit("}", 1)[-1] == tag), None)
        if glyph is None or not glyph.get(x) or not glyph.get(y):
            continue
        point = transforms(glyph), float(glyph.get(x)), float(glyph.get(y))
        groups[point].append(node)

    bad = {}
    for nodes in groups.values():
        if len({e.get("data-rv-kind") for e in nodes}) != 2:
            continue
        keys = ("data-hash", "data-rv-var", "data-rv-leg", "data-rv-line")
        fields = [k for k in keys if len({e.get(k) for e in nodes}) != 1]
        if fields:
            for node in nodes:
                bad[node.get("data-rv-id")] = fields
    return bad


def apply(d):
    d.conflicting_receivers = conflicting_receivers(d)
    for m in d.marks:
        if m.id in d.conflicting_receivers:
            d.flag(m, "overlapping receiver mismatch", d.conflicting_receivers[m.id])
    proven = rows(d)
    d.dot_definitions = {}
    d.method_overlays = {}
    if not proven:
        return
    dots = defaultdict(list)
    parent = {child: e for e in d.panel.iter() for child in e}

    def shifted(e):
        while e is not None:
            if e.get("transform"):
                return True
            e = parent.get(e)
        return False

    headers = defaultdict(list)
    centres = Counter()
    calls = defaultdict(list)
    observed = {m.id: m for m in d.marks}
    for e in d.panel.iter():
        if e.get("data-rv-kind") == "header":
            headers[e.get("data-hash")].append(e)
        if e.get("data-rv-kind") == "call":
            for shape in e.iter():
                if shape.tag.rsplit("}", 1)[-1] == "use" and shape.get("x") and shape.get("y"):
                    calls[float(shape.get("x")), float(shape.get("y"))].append((e, shape))
        if e.get("data-rv-kind") == "dot":
            # A drop notch and its circle are one target. Read the
            # circle inside the group and reject any local transform.
            for shape in e.iter():
                if shape.tag.rsplit("}", 1)[-1] == "circle" and shape.get("cx") and shape.get("cy"):
                    centre = float(shape.get("cx")), float(shape.get("cy"))
                    dots[e.get("data-rv-id")].append((e, centre))
                    centres[centre] += 1
    for m in d.marks:
        h = m.handle
        key = proven.get((h, m.line))
        if (not key or m.role != "dot" or m.line != m.end or m.lane or not m.hit
                or m.endpoints != (h, None) or m.id in d.tips or m.id in d.stroke_lanes
                or len(headers[h]) != 1 or len(dots[m.id]) != 1 or m.binding
                or d.dot_candidates.get(m.id, key) != key):
            continue
        header, = headers[h]
        (node, centre), = dots[m.id]
        x, y = centre
        if (centres[centre] != 1 or x != d.axes.get(h) or y + 5 != d.baselines.get(m.line)
                or shifted(header) or shifted(node) or any(e.get("transform") for e in node.iter())
                or not m.symbols[0] or m.symbols != (header.get("data-rv-var"), "")
                or node.get("data-rv-var") != m.symbols[0]
                or node.get("data-hash") != h or node.get("data-rv-to")
                or d.physical.get(int(node.get("data-rv-line", 0))) != m.line):
            continue
        # The browser can add text from an overlapping call to a
        # dot's hover. A column with several declarations cannot be
        # resolved on that dot when the call belongs to a different
        # operand or row, even if the headline is the same.
        for icon, shape in calls.get(centre, ()):
            q = observed.get(icon.get("data-rv-id"))
            if (shifted(shape) or q is None or q.role != "call"
                    or q.handle != h or q.line != m.line or q.end != m.end
                    or q.symbols != m.symbols or q.endpoints != m.endpoints
                    or q.lane != m.lane or q.words != m.words
                    or q.binding is not None and q.binding != key):
                break
        else:
            d.stats["bound targets"] += 1
            m.binding = key
            d.dot_definitions[h, m.line, m.lane] = key
            if len(calls.get(centre, ())) == 1:
                q = observed[calls[centre][0][0].get("data-rv-id")]
                if q.hit:
                    d.method_overlays[q.id] = m
