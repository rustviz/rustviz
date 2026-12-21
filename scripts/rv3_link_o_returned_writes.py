"""Old referents behind the results of calls.

Resolve each side of the written assignment independently. The right side
has already been evaluated on entry to the pointer producer. One retained
Drop precedes the normal store through its result. No alias to an input
of that producer is inferred.
"""
from html import unescape

from rv3_borrows import erased
from rv3_calls import call, logo
from rv3_contact import on_site, qualifier
from rv3_destruction import verify_retained
from rv3_link_payloads import agreement
from rv3_observe import READS, only, quote
from rv3_overwrites import same_place
from rv3_paths import check_path, written_row
from rv3_transfers import type_label
from rv3_writes import written


def normal(b, j, successor):
    e = b.events[j]
    block = b.blocks[e["at"][0]]
    return (b.rows[j]["lane"] == "normal" and block["real"] and not block["cleanup"]
            and block["end"] == e["at"] and block["checked"]
            and block["checked_targets"] == block["targets"] and successor
            and [x for x in block["targets"] if not b.blocks[x[0]]["cleanup"]] == [successor]
            and successor[1] == 0 and b.pred[tuple(successor)] == {tuple(e["at"])})


def supplied(b, j, end):
    e = b.events[j]
    if (e["k"] != "CallResult" or e["place"]["projection"] or not b.scratch(e["place"]["local"])
            or not normal(b, j, e["successor"]) or e["successor"][0] != b.events[end]["at"][0]
            or erased(e["type"]) != b.v[e["place"]["local"]]["ty"]
            or b.site(j)["callsite"] != b.v[e["place"]["local"]]["source"]["callsite"]):
        return
    c = call(b, j)
    if (not c or c.result != j or not c.written or c.written[-1] != "call"
            or c.block.get("call_source") != "Normal" or e.get("callable")
            or c.target() not in c.names() or c.site["macros"]
            or c.site["span"] != c.site["callsite"] or c.written[2] != c.written[3]):
        return
    return c


def lhs(b, e, fields, span, base):
    """Walk the HIR tree from the selected field back to the pointer call."""
    path = e["place"]["projection"][1:]
    if len(path) != len(fields):
        return False
    if not path:
        return (span[0]+1 == base[0] and span[1] == base[1]
                and b.d.source[span[0]:base[0]] == b"*")
    for step, text in reversed(list(zip(path, fields))):
        if not isinstance(step, dict) or set(step) != {"field"}:
            return False
        member = only(r for r in b.d.hir["field"] if r[4] == b.owner and r[:2] == span)
        if (not member or str(member[-1]) != text or step["field"] < 0
                or text.isdecimal() and text != str(step["field"])
                or not (text.isdecimal() or text.isidentifier())):
            return False
        span = member[6:8]
    return span == base


def retained(b, i, a):
    e, w = b.events[i], b.events[a]
    p = e["place"]
    n = only(b.peers(e["at"], "RuntimeDrop"))
    ref = only(b.peers(w["at"], "ReferentWrite", p))
    move = only(b.peers(w["at"], READS))
    if (n is None or ref is None or move is None or b.rows[n]["rule"]
            or w["op"] != "Use" or w["successor"] or not w["repr"]["glue"]
            or b.events[ref]["successor"] or b.events[move]["k"] != "Move"
            or b.events[move]["op"] != "Use" or b.events[move]["copy_type"]
            or len(b.events[move]["move_out"]) != 1 or b.events[move]["place"]["projection"]):
        return
    store = b.blocks[w["at"][0]]
    src = b.events[move]
    local = b.v[src["place"]["local"]]
    if (not store["real"] or not store["checked"] or store["cleanup"]
            or store["targets"] != store["checked_targets"]
            or any(b.rows[j]["lane"] != "normal" or b.site(j) != b.site(i) for j in (a, n, ref, move))
            or src["ordinal"] != 0 or src["fields"] or not src["repr"]["glue"]
            or not local["needs_drop"] or erased(src["type"]) != local["ty"]):
        return
    run = b.events[n]
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"])
            or any(k not in graph for r in graph.values() for k in r["targets"])
            or run["place"] != p or run["pointer"] or run["saved"] or run["guard"]
            or run["variant_gate"] or run["fields"] != w["fields"]
            or not erased(run["type"]) == erased(w["type"]) == erased(b.events[move]["type"])
            or [k for k, r in graph.items() if r["at"] == e["at"] and not r["cleanup"]] != [run["runtime"][0]]
            or verify_retained(b, e, run, graph) != p):
        return
    return n, ref, move


def label(fields):
    if not fields:
        return ""
    if len(fields) > 1:
        return "field " + ("." if fields[0].isdecimal() else "") + ".".join(fields)
    s, = fields
    if s.isdecimal():
        names = ["first", "second", "third", "fourth", "fifth"]
        if int(s) < len(names):
            return "the " + names[int(s)] + " field"
        return
    return "the field named " + s


def concrete(b, c, ty):
    if ty in {"std::string::String", "std::boxed::Box<std::string::String>"}:
        return True
    # A bare type spelling can be a parameter. For another named
    # destructor require the callee itself to construct the exact ADT.
    body = only(v for v in b.d.bodies.values()
                if v.get("name") == c.block["callee"] and v["kind"] == "Fn")
    if body and body["vars"][0]["ty"] == ty:
        return any(e["k"] == "Assignment" and e["op"] == "Aggregate"
                   and e["place"] == dict(local=0, projection=[]) and e.get("aggregate")
                   and e["aggregate"].get("adt") == ty and e["aggregate"].get("destructor")
                   for e in body["events"])


def direct(b, op, move, rhs, via, ty):
    c = supplied(b, rhs, via)
    if (not c or c.written[:2] != op[10:12] or b.events[rhs]["place"] != b.events[move]["place"]
            or erased(b.events[rhs]["type"]) != ty or not b.events[rhs]["repr"]["glue"]):
        return
    guard = ""
    target = c.target()
    name = type_label(ty)
    if not name:
        return
    if target == ty + "::default" and c.block["callee"] == "std::default::Default::default":
        name, guard, target = "value of type " + ty, " if needed", c.function
    elif not concrete(b, c, ty):
        return
    return c, name, guard, target


def staged(b, op, move, save, pointer, ty):
    """A move out of a call result precedes the reference-producing call."""
    s = b.events[save]
    if (s["k"] != "Assignment" or s["op"] != "Use" or s["successor"]
            or erased(s["type"]) != ty or ty != "std::string::String"
            or s["place"] != b.events[move]["place"] or not s["repr"]["glue"]
            or b.site(save)["macros"] or b.site(save)["span"] != list(op[10:12])):
        return
    j = only(b.peers(s["at"], READS))
    if j is None:
        return
    e = b.events[j]
    p = e["place"]
    index, name = only(p["projection"]), only(e["fields"])
    if (e["k"] != "Move" or e["op"] != "Use" or e["copy_type"] or e["ordinal"] != 0
            or len(e["move_out"]) != 1 or erased(e["type"]) != ty or b.site(j) != b.site(save)
            or not isinstance(index, dict) or set(index) != {"field"} or not name
            or name.isdecimal() and str(index["field"]) != name):
        return
    rhs = only(b.defs[p["local"]])
    if rhs is None or not b.reaches(rhs, j) or not (c := supplied(b, rhs, pointer)):
        return
    member = only(q for q in b.d.hir["field"] if q[4] == b.owner and q[:2] == op[10:12])
    expr = f"{c.target()}().{name}"
    if (not member or str(member[-1]) != name or member[6:8] != c.written[:2]
            or b.d.source[member[0]:member[1]].decode() != expr or c.written[-2] != 0
            or b.events[rhs]["successor"] != s["at"]
            or s["at"][1] >= b.events[pointer]["at"][1]):
        return
    part = label([name]) if name.isdecimal() else f"field {name}"
    if part:
        first = f"{part} of {c.target()}’s result moved out."
        return c, j, expr, first[0].upper()+first[1:]


def node(d, m):
    item = only(x for x in d.panel.iter() if x.get("data-rv-id") == m.id)
    if (item is not None and m.hit and not item.get("transform")
            and item.get("data-rv-kind") == m.role and m.end == m.line
            and d.physical.get(int(item.get("data-rv-line", 0))) == m.line
            and all(unescape(item.get("data-tooltip-" + k, "")) == w
                    for k, w in zip(("text", "brief"), m.words, strict=True))):
        return item


def logo_at(d, m, x, y):
    item = node(d, m)
    return (item is not None and item.get("data-hash") == m.handle
            and item.get("data-rv-var") == m.symbols[0] and item.get("data-rv-to", "") == m.symbols[1]
            and item.tag.rsplit("}", 1)[-1] == "text" and "".join(item.itertext()).strip() == "f"
            and (float(item.get("x", -1)), float(item.get("y", -1))) == (x, y))


def temporary(b, i, c, t):
    m = t.m
    key = b.d.temp_bindings.get(m.handle)
    head = only(u.m for u in b.target if u.m.role == "header" and u.m.handle == m.handle)
    if (not head or not head.hit or head.column != m.column or head.symbols != m.symbols
            or head.endpoints != (m.handle, None) or head.binding != key):
        return
    if (not m.hit or m.role != "dot" or m.column != "(temporary)" or m.lane
            or m.symbols != ("(temporary)", "") or m.endpoints != (m.handle, None)
            or m.end != m.line or not on_site(b, i, m) or not on_site(b, c.result, m)
            or not key or key != m.binding or key.body != b.body
            or key.local != b.events[c.result]["place"]["local"]
            or (key.start, key.stop) != c.written[:2]
            or b.d.columns.get(m.handle) != m.column):
        return
    d = b.d
    dot = node(d, m)
    if (dot is None or dot.get("data-hash") != m.handle or dot.get("data-rv-var") != m.symbols[0]
            or not d.on_branch(m) or m.handle not in d.axes or m.line not in d.baselines):
        return
    x, y = d.axes[m.handle], d.baselines[m.line]
    circle = only(z for z in dot if z.tag.rsplit("}", 1)[-1] == "circle")
    ends = [s.m for s in b.lines[m.line] if s.m.symbols == (c.target(), "(temporary)")
            and s.m.endpoints == (None, m.handle) and s.m.end == m.line and not s.m.lane]
    glyph = only(z for z in ends if logo(c, z))
    arrow = only(z for z in ends if z.role == "arrow")
    if (circle is None or circle.get("transform") or float(circle.get("cx", -1)) != x
            or float(circle.get("cy", -1)) != y-5 or not glyph or not arrow
            or glyph.words != [c.target()] * 2 or not logo_at(d, glyph, x+23, y)
            or arrow.words != [f"This temporary receives the value returned by {c.target()}.",
                               f"This temporary holds {c.target()}’s result."]):
        return
    el = node(d, arrow)
    if el is None or el.get("data-rv-to") != m.symbols[0]:
        return
    shaft = only(z for z in el if z.tag.rsplit("}", 1)[-1] == "polyline")
    tip = only(z for z in el if z.tag.rsplit("}", 1)[-1] == "polygon")
    return (shaft is not None and tip is not None and not shaft.get("transform") and not tip.get("transform")
            and list(map(float, shaft.get("points", "").split())) == [x+20, y-5, x+18, y-5]
            and list(map(float, tip.get("points", "").replace(",", " ").split()))
            == [x+18, y+1, x+5.25, y-5, x+18, y-11])


def behind(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    if (p["projection"][:1] != ["deref"] or not e["replace"] or e["drop_origins"]
            or not e["glue"] or e["glue_paths"] != [p] or e["tracked"] or e["drop_live"]
            or e["initialized"] or e["absent"] or e["arrivals"]
            or not b.scratch(l) or not b.v[l]["ref"] or b.v[l]["immutable_ref"]
            or not b.v[l]["ty"].startswith("&mut ") or not normal(b, i, e.get("normal"))):
        return
    a = same_place(b, i)
    if a is None or not (group := retained(b, i, a)):
        return
    n, ref, move = group
    site = b.site(i)
    op = written(b, a)
    if (not op or op[-1] != "assign" or op[2] != op[3] or op[2] != written_row(b, i)
            or site != b.site(a) or site["macros"] or site["span"] != site["callsite"]
            or list(op[6:8]) != site["span"]):
        return
    pointer = only(j for j in b.defs[l] if not b.events[j]["place"]["projection"])
    if pointer is None or not b.reaches(pointer, i) or not (via := supplied(b, pointer, i)):
        return
    w = b.events[a]
    fields = w["fields"]
    if not lhs(b, e, fields, op[6:8], via.written[:2]):
        return
    rhs = b.definition(move)
    ty = erased(w["type"])
    slot = label(fields)
    if rhs is None or slot is None:
        return
    short = f"through {via.target()}’s returned reference"
    long = f"in {slot} reached " + short if slot else short
    short = f"in {slot} " + short if slot else short
    if source := direct(b, op, move, rhs, pointer, ty):
        c, name, guard, target = source
        full = f"Rust drops the old {name} {long}{guard}, then moves {target}’s result there."
        brief = f"Old {name} dropped{guard} {short}, then {target}’s result moved there."
        return (i, n), (rhs, pointer, a, ref, move), (), c, full, brief, None
    if source := staged(b, op, move, rhs, pointer, ty):
        c, taken, expr, first = source
        full = f"Rust drops the old String {short}, then stores the value moved from {expr}."
        brief = f"Old String dropped {short}, then the value from {expr} moved there."
        return (i, n), (pointer, a, ref, move), (c.result, taken, rhs), c, full, brief, first


def glyph(b, i, c, t):
    m = t.m
    if (not m.hit or m.binding or m.end != m.line or m.column != "" or m.lane or not m.handle
            or m.endpoints != (None, None) or m.symbols != (c.target(), "")
            or m.id.rsplit("@L", 1)[0] != c.target() + ">" or not logo(c, m)
            or not on_site(b, i, m) or not on_site(b, c.result, m)):
        return
    # Two independent call glyphs can occupy the same row. Each
    # must attach to its own code token and land in a distinct slot.
    d = b.d
    same = [s.m for s in b.lines[m.line] if s.m.role == "fn" and s.m.endpoints == (None, None)
            and not s.m.symbols[1] and not s.m.column]
    if m.line not in d.baselines or not d.on_branch(m) or not 1 <= len(same) <= 2:
        return
    y = d.baselines[m.line]
    if len(same) == 1:
        return logo_at(d, m, 14, y)
    other = only(z for z in same if z != m)
    if not other or other.handle == m.handle or other.symbols == m.symbols:
        return
    return ((logo_at(d, m, 14, y) and logo_at(d, other, 2, y+15))
            or (logo_at(d, m, 2, y+15) and logo_at(d, other, 14, y)))


def retained_tail(b, i, c, via, first, after):
    """Check the moved projection and the other retained field on the temporary."""
    origin, taken, _ = via
    if origin != c.result:
        return
    root = b.events[origin]["place"]
    moved = b.events[taken]
    name = only(moved["fields"])
    member = only(moved["place"]["projection"])
    if not name or not (name.isidentifier() or name.isdecimal()) or not isinstance(member, dict):
        return
    part = label([name]) if name.isdecimal() else f"field {name}"
    if not part or first != part[0].upper()+part[1:]+f" of {c.target()}’s result moved out.":
        return
    sites = [j for j in b.kind["DropSite"] if b.events[j]["place"] == root
             and b.rows[j]["lane"] == "normal"]
    if not any(after):
        return not sites
    if after != [[("", f"Rust skips {part} of this temporary and drops the remaining initialized fields.")],
                 [("", f"Initialized fields dropped, skipping {part} of this temporary.")]]:
        return
    j = only(sites)
    if j is None:
        return
    e = b.events[j]
    store = b.blocks[b.events[i]["normal"][0]]
    target = [e["at"][0], 0]
    if (not normal(b, j, e["normal"]) or e["replace"] or not e["tracked"] or not e["drop_live"]
            or not e["glue"] or e["initialized"] != [root] or e["absent"] != [moved["place"]]
            or not store["checked"] or store["targets"] != store["checked_targets"]
            or [k for k in store["targets"] if not b.blocks[k[0]]["cleanup"]] != [target]):
        return
    n = only(b.peers(e["at"], "RuntimeDrop"))
    if n is None:
        return
    other = b.events[n]
    place = other["place"]
    field = only(place["projection"])
    sibling = only(other["fields"])
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    return (place["local"] == root["local"] and isinstance(field, dict) and set(field) == {"field"}
            and field != member and sibling and sibling != name
            and (sibling.isidentifier() or str(field["field"]) == sibling)
            and name.isdecimal() == sibling.isdecimal()
            and not other["pointer"] and not other["guard"] and not other["variant_gate"] and not other["saved"]
            and erased(other["type"]) == "std::string::String"
            and len(graph) == len(b.raw["runtime_graph"])
            and all(k in graph for r in graph.values() for k in r["targets"])
            and [k for k, r in graph.items() if r["at"] == e["at"] and not r["cleanup"]] == [other["runtime"][0]]
            and verify_retained(b, e, other, graph) == place)


def complete(b, i, c, t, hit, first, via):
    """Allow only the other actions independently explained by this call."""
    if any("On this path, " in s for s in t.m.words):
        return False
    before, after = [], []
    for seq, (start, size) in zip(t.words, hit[1:], strict=True):
        before.append(seq[:start])
        after.append(seq[start+size:])
    if first:
        return not any(before) and retained_tail(b, i, c, via, first, after)
    if any(after):
        return False
    if not any(before):
        return True
    if c.target() != "Box::new" or set(c.args) != {1}:
        return False
    j = c.args[1]
    rhs = b.definition(j)
    inner = supplied(b, rhs, c.result) if rhs is not None else None
    return (inner and inner.target() == "String::new" and b.events[j]["k"] == "Move"
            and b.events[j]["move_out"] and b.events[j]["place"] == b.events[rhs]["place"]
            and inner.written[:2] == tuple(c.block["arguments"][0]["callsite"])
            and before == [[("", "The result of String::new moves to Box::new.")],
                           [("", "Move from String::new’s result to Box::new.")]])


def proof(b, i):
    if not (chain := behind(b, i)):
        return
    drops, writes, via, c, full, brief, first = chain
    span = c.written[:2]
    leg = any(h[4] == b.owner and h[0] <= span[0] < span[1] <= h[1] for h in b.d.hir["leg"])

    def cite(t):
        explain, short = quote(full), "[Oo]" + quote(brief[1:])
        if first:
            if not temporary(b, i, c, t):
                return
            taken = "["+first[0]+first[0].lower()+"]"+quote(first[1:])
            head = [taken, quote("You can’t use the whole temporary.")]
            explain, short = [*head, explain], [*head, short]
        elif not glyph(b, i, c, t):
            return
        hit = t.match(explain, short, context=qualifier(b, i, distinguish=leg))
        path = agreement(t, hit)
        if (path not in (None, "On this path, ") and complete(b, i, c, t, hit, first, via)
                and all(check_path(b, j, t.m, path) for j in writes + via)):
            return hit
    citation = only(hit for t in b.lines[written_row(b, i)] if (hit := cite(t)))
    if citation:
        return drops, writes, via, [citation]


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (record := proof(b, i)):
            continue
        drops, writes, via, hits = record
        if not any(b.reasons[n] or b.rows[n]["rule"] for n in drops):
            b.record(drops, hits, "old referent before storing a call result",
                     via=writes + via, unbound="fn")
