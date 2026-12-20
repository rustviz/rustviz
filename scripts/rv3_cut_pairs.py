"""Two equally plausible temporary axes require a complete assignment.

Each reached caption independently specifies a consumer and, for a
shared invocation, an input number. Confirm both chains, the typed
drops and the geometry. Do not install these candidates as general
bindings or use the left-to-right order of the columns.
"""
from collections import defaultdict
from html import unescape

from rv3_calls import call, logo
from rv3_cut_inputs import consistent, drop, input_chain
from rv3_cut_text import argument_text, DESTROY, dot_text, phrase, right_row
from rv3_observe import only
from rv3_paths import written_row


def node(d, m):
    elem = only(el for el in d.panel.iter() if el.get("data-rv-id") == m.id)
    if (elem is None or elem.get("transform") or elem.get("data-rv-kind") != m.role
            or any(unescape(elem.get("data-tooltip-" + k, "")) != w
                   for k, w in zip(("text", "brief"), m.words, strict=True))):
        return
    if m.role != "header" and d.physical.get(int(elem.get("data-rv-line", 0))) != m.line:
        return
    return elem


def column(b, h, options, line):
    d = b.d
    name = d.columns.get(h)
    if (not name or not name.startswith("(temporary") or h not in d.axes or h in d.chosen
            or h in d.temp_bindings or d.declared.get(h) or d.temp_options.get(h) != options):
        return
    marks = [m for m in d.marks if h in m.endpoints or m.handle == h]
    if not marks or any(not m.hit or m.binding or b.binding(m, h) or m.lane
                        or d.stroke_lanes.get(m.id) or node(d, m) is None for m in marks):
        return
    items = [t for t in b.target if t.m in marks]
    if len(items) != len(marks):
        return
    header = only(t.m for t in items if t.m.role == "header")
    point = only(t for t in items if t.m.role == "dot")
    if (not header or header.handle != h or header.endpoints != (h, None)
            or header.column != name or header.symbols[0].partition("@")[0] != name or header.symbols[1]
            or not point or point.m.handle != h or point.m.column != name or point.m.endpoints != (h, None)
            or point.m.symbols != header.symbols or not all(m.role == "header" or
                (m.line == m.end == line and d.on_branch(m)) for m in marks)):
        return
    head = node(d, header)
    if (head is None or head.get("data-hash") != h or head.get("data-rv-var") != header.symbols[0]
            or head.get("data-rv-label", name) != name or "".join(head.itertext()).strip() != name or float(head.get("x", -1)) != d.axes[h]
            or header.words != ["A temporary value with no variable name."] * 2):
        return
    elem = node(d, point.m)
    circle = only(child for child in elem if child.tag.rsplit("}", 1)[-1] == "circle")
    x, y = d.axes[h], d.baselines[line]
    if (circle is None or circle.get("transform") or elem.get("data-hash") != h
            or elem.get("data-rv-var") != header.symbols[0] or float(circle.get("cx", -1)) != x
            or float(circle.get("cy", -1)) + 5 != y):
        return
    if len(items) == 2:
        return point, None, None
    arrow = only(t for t in items if t.m.role == "arrow")
    fn = only(t for t in items if t.m.role == "fn")
    if (len(items) != 4 or not arrow or not fn or arrow.m.symbols != fn.m.symbols
            or arrow.m.handle is not None or arrow.m.column or arrow.m.symbols[1] != header.symbols[0]
            or arrow.m.endpoints != (None, h) or fn.m.endpoints != (None, h)):
        return
    for t in (fn, arrow):
        el = node(d, t.m)
        if (el.get("data-rv-to") != header.symbols[0] or el.get("data-rv-from")
                or el.get("data-rv-var") != t.m.symbols[0]):
            return
    # Both the shaft and arrowhead must terminate on this axis. A
    # swapped data-rv-to alone does not establish the physical link.
    el = node(d, arrow.m)
    shaft = only(s for s in el if s.tag.rsplit("}", 1)[-1] == "polyline")
    tip = only(s for s in el if s.tag.rsplit("}", 1)[-1] == "polygon")
    glyph = node(d, fn.m)
    if (shaft is None or tip is None or shaft.get("transform") or tip.get("transform")
            or [float(j) for j in shaft.get("points", "").split()] != [x+20, y-5, x+18, y-5]
            or [float(j) for j in tip.get("points", "").replace(",", " ").split()]
                != [x+18, y+1, x+5.25, y-5, x+18, y-11]
            or float(glyph.get("x", -1)) != x+23 or float(glyph.get("y", -1)) != y
            or glyph.get("data-hash") != fn.m.handle):
        return
    return point, arrow, fn


def initial(b, v, t):
    """Read a pre-call transfer without assuming who owns it after a
    mutable call. Match the array contents through the same boxed input.
    """
    from rv3_results import vec_array
    if v.how != "mutably" or b.v[v.local]["ty"] != "std::vec::Vec<std::string::String>":
        return
    arr = vec_array(b, call(b, v.maker))
    if arr is None or b.events[arr]["aggregate"]["arity"] != 1:
        return
    a = b.events[arr]
    box = only(k for k in b.defs[a["place"]["local"]] if not b.events[k]["place"]["projection"])
    moved = only(b.peers(a["at"], "Move"))
    origin = None if moved is None else b.definition(moved)
    if (box is None or origin is None or not consistent(b, [box, origin])
            or b.events[origin]["k"] != "CallResult" or b.events[box]["k"] != "CallResult"
            or b.events[moved]["ordinal"] != 0 or b.events[moved]["op"] != "Aggregate"
            or b.events[moved]["copy_type"] or not b.events[moved]["move_out"]
            or b.events[moved]["place"] != b.events[origin]["place"]
            or b.events[origin]["type"] != "std::string::String"
            or b.events[moved]["type"] != b.events[origin]["type"]):
        return
    producer = call(b, origin)
    a, z = b.site(v.maker)["callsite"]
    if (producer.site["macros"] or not producer.written or producer.written[-2:] != (0, "call")
            or producer.target() not in producer.names() or not a < producer.written[0] < producer.written[1] < z):
        return
    maker = producer.target()
    start = (f"Before calling {v.name}, {maker}()’s result moved into element 0 of the vector "
             f"borrowed for argument {v.slot}.")
    return phrase(t, [start, f"The mutable borrow ends when {v.name} returns.", "Vector dropped."],
                  [start, f"Vector borrowed mutably until {v.name} returns.", "This temporary dropped."])


def captions(b, v, members, numbered):
    point, arrow, fn = members
    if not right_row(b, v, point):
        return
    if not arrow:
        # Bare drops must name the input ordinal in both styles.
        site = b.site(v.maker)
        if (not numbered or not site["macros"] or site["macros"][-1][-1] != "vec"
                or not b.v[v.local]["ty"].startswith("std::vec::Vec<")
                or b.events[v.maker]["k"] != "CallResult"):
            return
        hit = initial(b, v, point)
        if hit:
            return [hit]
        for long, short in dot_text(b, v):
            hit = phrase(point, long + DESTROY[0], short + DESTROY[1])
            if hit and hit[1][0] == hit[2][0] == 0:
                return [hit]
        return
    producer = call(b, v.maker)
    if (not producer or not producer.written or producer.site["macros"]
            or not logo(producer, fn.m) or producer.target() not in producer.names()
            or producer.target() != arrow.m.symbols[0] or fn.m.words != [producer.target()]*2
            or not right_row(b, v, arrow)):
        return
    receipt = phrase(arrow, *argument_text(v, producer.target(), numbered))
    finish = phrase(point, *DESTROY)
    if receipt and finish and all(ref[0] == 0 for hit in (receipt, finish) for ref in hit[1:]):
        return [receipt, finish]


def pairs(b):
    d = b.d
    groups = defaultdict(list)
    for i in b.kind["Borrow"]:
        l = b.events[i]["place"]["local"]
        if not any((b.body, l) in options and len(options) == 2 for options in d.temp_options.values()):
            continue
        v = input_chain(b, i)
        if v and v.style == "direct" and v.count == 2 and drop(b, v):
            groups[written_row(b, i)].append(v)
    for line, pair in groups.items():
        if len(pair) != 2:
            continue
        a, z = pair
        same = a.final == z.final
        if (a.local == z.local or a.maker == z.maker or a.store == z.store or a.how != z.how
                or b.v[a.local]["ty"] != b.v[z.local]["ty"]
                or b.events[a.maker]["callee"] != b.events[z.maker]["callee"]
                or b.site(a.maker)["callsite"] == b.site(z.maker)["callsite"]
                or same and (a.name != z.name or {a.slot, z.slot} != {1, 2})
                or not same and a.name == z.name):
            continue
        options = {(b.body, v.local) for v in pair}
        handles = [h for h, candidates in d.temp_options.items() if options.intersection(candidates)]
        if (len(handles) != 2 or options.intersection(d.iterators)
                or len({d.axes.get(h) for h in handles}) != 2):
            continue
        members = {h: column(b, h, options, line) for h in handles}
        if not all(members.values()) or len({bool(x[1]) for x in members.values()}) != 1:
            continue
        choices = [only((h, hits) for h, marks in members.items() if (hits := captions(b, v, marks, same)))
                   for v in pair]
        if not all(choices) or choices[0][0] == choices[1][0]:
            continue
        evidence = [n for v in pair for n in (*v.ids, *v.via, *drop(b, v))]
        if not consistent(b, evidence):
            continue
        for v, (_, hits) in zip(pair, choices, strict=True):
            via = list(dict.fromkeys([v.maker, *(k for k in evidence if k not in v.ids)]))
            yield v.maker, v.ids, hits, via


def placed(b, indices, citations, via, maker):
    """Recheck both sides on demand, independent of previous conclusions."""
    if len(indices) != 2 or len(citations) not in (1, 2):
        return False
    return only(v for v in pairs(b) if v == (maker, indices, citations, via)) is not None
