"""Ordered Box::drop receivers and their remaining contents on normal paths."""
import re
from math import isclose

from rv3_contact import anchors, field_at, on_site, qualifier
from rv3_departures import routes
from rv3_destruction import covers, path_context, verify_retained
from rv3_inventory import postdominates, runtime_place
from rv3_link_branch_ends import decision
from rv3_link_o_boxfields import child_mark, children
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement
from rv3_observe import WRITERS, only, quote
from rv3_overwrites import same_place
from rv3_paths import check_path, written_row


def linear(b, e, graph, runs):
    """Follow the sole entry, allowing just a boolean test around one drop.

    Both successors of that test must resume at the same next operation.
    The normal walk must consume exactly this lowering, ending in the
    destructor for the outer Box, with no detour through a cleanup.
    """
    at = e["at"]
    inside = {k for k, r in graph.items() if r["at"] == at and not r["cleanup"]}
    if not inside or not any(graph[k]["op"] == "box" for k in inside):
        return
    entries = {0} & inside
    for k, r in graph.items():
        if k not in inside:
            entries.update(inside.intersection(r["targets"]))
    start = only(entries)
    if start is None:
        return
    seen = set()
    calls = []
    drops = []
    k = start
    while k in inside:
        if k in seen:
            return
        seen.add(k)
        node = graph[k]
        flag = None
        if node["op"] == "switch":
            flag = node["flag"]
            if (not flag or node["box"] or node["dispatch"]
                    or set(node["targets"]) != {flag["on"], flag["off"]}
                    or len(node["targets"]) != 2 or flag["on"] == flag["off"]):
                return
            k = flag["on"]
            if k not in inside or k in seen:
                return
            seen.add(k)
            node = graph[k]
        if node["dispatch"] or node["flag"]:
            return
        nxt = only(t for t in node["targets"] if not graph[t]["cleanup"])
        if nxt is None or flag and nxt != flag["off"]:
            return
        if node["op"] == "drop" and not calls and not node["box"]:
            n = only(n for n in runs if b.events[n]["runtime"][0] == k)
            if n is None or bool(flag) != bool(b.events[n]["guard"]):
                return
            drops.append(n)
        elif (node["op"] == "box" and node["box"] and not flag
              and postdominates(b.raw, at, k)):
            calls.append(k)
        else:
            return
        k = nxt
    if seen == inside and calls and set(drops) == set(runs):
        return start, drops, calls


def trace(b, operation, depth, root, entry, point, known):
    """Check each fresh pointer back to the same Box local.

    The exporter verifies unique definitions, the cast, types and
    dominance. Every intermediate extraction here must agree with the
    path seen at the destructor for the corresponding inner Box.
    """
    place = runtime_place(b.raw, operation)
    if not place or place["local"] != root:
        return
    if not depth:
        if not operation["pointer"] and place == dict(local=root, projection=[]):
            return place
        return
    pointer = operation["pointer"]
    if not pointer or len(pointer["path"]) != depth:
        return
    local = root
    previous = -1
    for j, step in enumerate(reversed(pointer["path"])):
        addr = step["at"]
        path = (["deref"] if j else []) + [{"field": 0}, {"field": 0}]
        if (step["op"] != "Box" or addr[0] != entry or addr[1] <= previous
                or point[0] == entry and addr[1] >= point[1]
                or step["input"] != dict(local=local, projection=path)
                or step["dest"]["local"] < len(b.v) or step["dest"]["projection"]
                or known.setdefault(j, step) != step):
            return
        previous = addr[1]
        local = step["dest"]["local"]
    if operation["place"]["local"] == local:
        return place


def suffix(run, place, depth, ty):
    p = place["projection"]
    if p[:depth] != ["deref"] * depth:
        return
    more = p[depth:]
    if not more and not run["fields"] and run["type"] == ty:
        return "", None
    if len(more) != 1 or not isinstance(more[0], dict):
        return
    if "field" in more[0]:
        index = more[0]["field"]
        name = only(run["fields"])
        if (not name or index < 0 or name.isdecimal() and name != str(index)
                or not name.isdecimal() and not name.isidentifier()):
            return
        return "." + name, index
    bounds = more[0].get("subslice")
    if not bounds or bounds["from_end"] or run["fields"] or run["guard"]:
        return
    item = re.fullmatch(r"\[(.+); ([0-9]+)\]", ty)
    a, z = bounds["from"], bounds["to"]
    if (item and 0 <= a < z <= int(item[2]) and z - a != int(item[2])
            and run["type"] == f"[{item[1]}; {z-a}]"):
        return (f"[{a}]" if z == a + 1 else f"[{a}..{z}]"), None


def checked(b, k):
    bb = b.blocks[k]
    if not bb["real"] or bb["cleanup"] or not bb["checked"]:
        return False
    if bb["targets"] == bb["checked_targets"]:
        return True
    # Borrowck can include a FalseEdge to the sibling variant. Both
    # entries must be direct outcomes of the same discriminant test.
    pred = only(b.pred[k, 0])
    if (not pred or bb["end"] != [k, 0] or len(bb["targets"]) != 1 or len(bb["checked_targets"]) != 2
            or bb["targets"] != bb["checked_targets"][:1]):
        return False
    other, offset = bb["checked_targets"][1]
    if offset or other == k or [other, 0] in bb["targets"] or b.pred[other, 0] != {pred}:
        return False
    a = decision(b, pred[0], k)
    c = decision(b, pred[0], other)
    return (a and c and a[0][0] == c[0][0] == "variant" and a[0][1] != c[0][1]
            and a[1] == c[1] and b.blocks[other]["real"] and not b.blocks[other]["cleanup"])


def precedes(b, move, drop):
    """Every normal path to this site has passed the missing part's Move."""
    first, pos = b.events[move]["at"]
    last, stop = b.events[drop]["at"]
    if first == last:
        return pos < stop
    todo = [last]
    seen = set()
    while todo:
        k = todo.pop()
        if k in seen:
            continue
        seen.add(k)
        if not checked(b, k):
            return False
        if k == first:
            continue
        prior = {u for u, _ in b.pred[k, 0] if b.blocks[u]["real"] and not b.blocks[u]["cleanup"]}
        if k == 0 or not prior:
            return False
        todo.extend(prior)
    return first in seen


def residual(b, i):
    """Check moves on absent projections and the drop paths reaching this site."""
    e = b.events[i]
    missing, retained = e["absent"], e["initialized"]
    if e["at"][0] and not e["arrivals"]:
        return
    for route in e["arrivals"]:
        path = route["via"]
        if (not route["root"] or not route["any"] or route["absent"] or not path
                or path[-1] != e["at"][0] or not all(checked(b, u) for u in path)
                or any([v, 0] not in b.blocks[u]["targets"] for u, v in zip(path, path[1:]))):
            return
        for part in route["parts"]:
            if part["absent"] and part["place"] not in missing or part["init"] and part["place"] not in retained:
                return
        for p in missing:
            if p not in retained and not only(a for a in route["parts"] if a["place"] == p
                                              and a["absent"] and not a["init"]):
                return
    moves = []
    for p in missing:
        j = only(j for j in b.kind["Move"] if b.events[j]["place"] == p)
        if (j is None or not b.events[j]["move_out"] or b.events[j]["copy_type"]
                or b.rows[j]["lane"] != "normal" or p["local"] != e["place"]["local"]
                or not p["projection"] or p["projection"][0] != "deref"
                or p not in retained and not precedes(b, j, i)):
            return
        moves.append(j)
    # An entry-block destructure can have no predecessor records.
    # A definite earlier move must still be represented in the residual.
    for j in b.kind["Move"]:
        p = b.events[j]["place"]
        if p["local"] == e["place"]["local"] and p not in missing and precedes(b, j, i):
            return
    return moves


def array_parts(e, bounds, size, depth):
    """A subslice is precisely the untouched interval between the moved elements."""
    removed = set()
    for p in e["absent"]:
        steps = p["projection"]
        if (p in e["initialized"] or len(steps) != depth + 1 or steps[:-1] != ["deref"] * depth
                or not isinstance(steps[-1], dict) or set(steps[-1]) != {"constant_index"}):
            return False
        q = steps[-1]["constant_index"]
        n = q["offset"]
        if q["from_end"] or q["min_length"] != size or n in removed or not 0 <= n < size:
            return False
        removed.add(n)
    a, z = bounds["from"], bounds["to"]
    return len(removed) == size - (z - a) and all(n < a or n >= z for n in removed)


def sequence(b, i):
    e = b.events[i]
    p, at = e["place"], e["at"]
    l = p["local"]
    if (p["projection"] or not b.root(l) or not b.v[l]["ty"].startswith("std::boxed::Box<")
            or not b.v[l]["needs_drop"] or e["drop_origins"] or not e["glue"] or not e["drop_live"]
            or not e["tracked"] or e["glue_paths"] != [p] or p not in e["initialized"]
            or p in e["absent"] or b.site(i)["macros"] or b.site(i)["callsite"] != b.site(i)["span"]):
        return
    block = b.blocks[at[0]]
    if (not block["real"] or block["cleanup"] or block["end"] != at
            or not block["checked"] or block["checked_targets"] != block["targets"]
            or e["normal"] not in block["targets"]
            or [q for q in block["targets"] if not b.blocks[q[0]]["cleanup"]] != [e["normal"]]
            or len(routes(b.d, b.raw).origins(at)) != 1 or contrary(b, i)):
        return
    runs = list(b.peers(at, "RuntimeDrop"))
    if any(b.rows[j]["rule"] or b.reasons[j] for j in runs):
        return
    graph = {r["bb"]: r for r in b.raw["runtime_graph"]}
    if (len(graph) != len(b.raw["runtime_graph"])
            or any(t not in graph for r in graph.values() for t in r["targets"])):
        return
    moves = residual(b, i)
    if moves is None:
        return
    order = linear(b, e, graph, runs)
    if not order:
        return
    entry, drops, calls = order
    pointers, receivers = {}, set()
    ty = b.v[l]["ty"]
    for d, k in enumerate(reversed(calls)):
        call = graph[k]["box"]
        owner = dict(local=l, projection=["deref"] * d)
        if (not ty.startswith("std::boxed::Box<") or not ty.endswith(">")
                or call["receiver"] < len(b.v) or call["receiver"] in receivers
                or call["borrow"][0] != k or call["borrow"][1] < 0
                or call["method"] not in {"std::ops::Drop::drop", "core::ops::drop::Drop::drop"}
                or trace(b, call, d, l, entry, call["borrow"], pointers) != owner
                or owner in e["absent"] or owner not in e["initialized"]):
            return
        ty = ty[len("std::boxed::Box<"):-1]
        receivers.add(call["receiver"])
    depth = len(calls)
    inside = dict(local=l, projection=["deref"] * depth)
    if not drops and (depth == 1 or not any(covers(inside, a) and a not in e["initialized"]
                                          for a in e["absent"])):
        return
    parts = []
    for j in drops:
        run = b.events[j]
        if (run["variant_gate"] or run["saved"] or run["guard"] and run["guard"]["switch"] not in graph):
            return
        place = verify_retained(b, e, run, graph)
        if (not place or trace(b, run, depth, l, entry, run["runtime"], pointers) != place
                or run["guard"] and (place not in e["initialized"] or place not in e["absent"])
                or any(covers(a, place) and (not run["guard"] or a not in e["initialized"])
                       for a in e["absent"])):
            return
        name = suffix(run, place, depth, ty)
        if not name:
            return
        if name[0].startswith("["):
            bounds = place["projection"][-1]["subslice"]
            size = int(ty.rsplit("; ", 1)[-1][:-1])
            if not array_parts(e, bounds, size, depth):
                return
        parts.append((j, *name))
    if any(q["dest"]["local"] in receivers for q in pointers.values()):
        return
    fields = [index for _, _, index in parts]
    if len(parts) > 1 and (None in fields or sorted(set(fields)) != fields):
        return
    if len({s for j, s, _ in parts}) == len(parts):
        return depth, parts, moves


def touching(d, m, x, y):
    """A branch dot must meet this column's stroke at this point.

    A hollow line has two parallel sides. Require both ends of the
    same cross-section, with the dot on their actual centerline.
    """
    if not m.lane:
        return x == d.axes[m.handle]
    sides = []
    for stroke, node in d.strokes:
        if (stroke.role != "branch_line" or stroke.handle != m.handle or stroke.lane != m.lane
                or not stroke.line <= m.line <= stroke.end or node.get("transform")
                or node.get("x1") is None):
            continue
        try:
            a, b, c, z = (float(node.get(attr)) for attr in ("x1", "y1", "x2", "y2"))
        except (TypeError, ValueError):
            return False
        if "hollow" not in node.get("class", "").split():
            if (x, y) in ((a, b), (c, z)):
                return True
            continue
        for u, v, w, h in sides:
            if (isclose(a-u, c-w, abs_tol=1e-7) and isclose(b-v, z-h, abs_tol=1e-7)
                    and (a, b) != (u, v) and isclose((a-u)*(c-a) + (b-v)*(z-b), 0, abs_tol=1e-7)
                    and (x, y) in (((a+u)/2, (b+v)/2), ((c+w)/2, (z+h)/2))):
                return True
        sides.append((a, b, c, z))
    return False


def dot(d, m, *, lower=False):
    """Confirm the actual circle, viewer hit, symbol and displayed column."""
    if (m.role != "dot" or not m.binding or not m.hit or m.end != m.line
            or m.endpoints != (m.handle, None) or m.handle not in d.axes
            or not m.column or d.columns.get(m.handle) != m.column
            or m.symbols != (m.id.rsplit("@L", 1)[0], "")
            or m.symbols[0].partition("@")[0].partition(".")[0] != m.binding.name):
        return
    node = only(n for n in d.panel.iter() if n.get("data-rv-id") == m.id)
    if (node is None or node.get("data-hash") != m.handle
            or node.get("data-rv-var") != m.symbols[0]
            or node.get("transform")):
        return
    circle = only(n for n in node.iter() if n.tag.rsplit("}", 1)[-1] == "circle")
    if circle is None or circle.get("transform"):
        return
    try:
        x, y = float(circle.get("cx")), float(circle.get("cy"))
        row = int(node.get("data-rv-line", 0))
    except (TypeError, ValueError):
        return
    return (d.physical.get(row) == m.line and y + (-5 if lower else 5) == d.baselines.get(m.line)
            and d.on_branch(m) and touching(d, m, x, y))


def anchor(b, i, t, name, leave, *, lower=False):
    m = t.m
    key = m.binding
    if (not dot(b.d, m, lower=lower) or m.column != name or key != b.d.chosen.get(m.handle)
            or (m.line != leave.line if leave else not on_site(b, i, m))
            or (key.start, key.stop) not in b.d.tokens.get(m.handle, ())
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
        return
    ctx = path_context(b, i, t, leave)
    if ctx and ctx[0] == name:
        return ctx[1]


def departing_child(b, i, parent, name, path, leave, part):
    """At a return both field and owner must be on the same HIR leg."""
    j, index, field = part
    column = name + "." + field
    if b.events[j]["guard"]:
        return
    label = quote(column)
    members = b.d.members[parent.binding]
    if (index,) in members and field_at(members, (index,)) != field:
        return

    def hit(t):
        m = t.m
        if (m.column != column or m.binding != parent.binding or m.lane != parent.lane
                or m.line != leave.line or m.handle == parent.handle or not dot(b.d, m)
                or m.binding != b.d.chosen.get(m.handle)
                or m.symbols != (parent.symbols[0] + "." + field, "")
                or not routes(b.d, b.raw).lane(m, leave.span)):
            return
        claim = t.match("[Tt]he value in " + label + r" is dropped here\.", label + r" dropped\.",
                        context=qualifier(b, i, leave))
        if agreement(t, claim) == path:
            return claim
    return only(c for t in b.participants[b.events[i]["place"]["local"]] if (c := hit(t)))


def split(b, i, first, name, leave, full, brief):
    """The two lines of a residual branch can be drawn on distinct dots.

    Require exactly the branch point and its own lowered Break leg.
    Both independent captions must select that identical residual, with
    the first action on the branch point and the last on the exit leg.
    """
    if not leave or not leave.residual or len(full) != 2:
        return
    m = first.m
    context = anchor(b, i, first, name, leave)
    if not context:
        return
    head = first.match(full[0], brief[0], context=context)
    path = agreement(first, head)
    if not path or "?" not in path:
        return
    rt = routes(b.d, b.raw)
    label = only(k for k, leg in rt.lowered.items()
                 if leg[7:9] == leave.span and leg[-2:] == ("question", "Break"))
    if not label:
        return
    lane = "/".join(x for x in (m.lane, label) if x)

    def second(t):
        other = t.m
        if (other.lane != lane or other.handle != m.handle or other.symbols != m.symbols
                or other.binding != m.binding or other.line != m.line):
            return
        ctx = anchor(b, i, t, name, leave, lower=True)
        if not ctx:
            return
        claim = t.match(full[1], brief[1], context=ctx)
        if agreement(t, claim) == path:
            return claim
    tail = only(c for t in b.lines[m.line] if (c := second(t)))
    if tail:
        return [head, tail]


def replacement_source(b, i):
    """An adjacent, separate replacement caption must use the actual moved local."""
    store = same_place(b, i)
    if store is None:
        return
    step = only(b.peers(b.events[store]["at"], "Move"))
    save = b.definition(step) if step is not None else None
    if save is None or b.events[save]["k"] != "Assignment":
        return
    move = only(b.peers(b.events[save]["at"], "Move"))
    if move is None:
        return
    p = b.events[move]["place"]
    key = only(k for k in b.d.chosen.values() if k.body == b.body and k.local == p["local"])
    site = b.site(move)
    if (not key or p["projection"] or site["macros"] or site != b.site(save)
            or not only(r for r in b.d.hir["use"] if r[4] == b.owner and list(r[:2]) == site["span"]
                        and r[5:7] == (key.start, key.stop) and r[-1] == key.name)):
        return
    return key.name


def neighbors(b, i, t, ranges, name, depth, path):
    """Veto extra assertions about this row even outside the paid interval."""
    m = t.m
    header = only(u.m for u in b.target if u.m.role == "header" and u.m.handle == m.handle)
    if (not header or not header.hit or header.column != m.column or header.symbols != m.symbols
            or header.endpoints != (m.handle, None) or header.binding != m.binding):
        return False
    prior, later = [], []
    for words, (start, length) in zip(t.words, ranges, strict=True):
        prior.append(words[:start])
        later.append(words[start+length:])
    if not any(prior) and not any(later):
        return True
    if m.column != name:
        return False
    if b.events[i]["replace"]:
        src = replacement_source(b, i)
        return (src and not any(prior) and not path and later == [
            [("", f"{name} now holds a Box."), ("", f"{name} receives the value moved from {src}."),
             ("", f"Moving the whole value carries the value from *{src} into *{name}.")],
            [("", f"{name} holds a Box."), ("", f"Store the value moved from {src} in {name}."),
             ("", f"The value from *{src} goes to *{name} with the whole value.")]])
    if any(prior):
        if any(later) or not prior[0] or not path:
            return False
        p = prior[0][0][0]
        value = "*" * depth + name
        if not p and path == "When ? takes the early exit, ":
            return prior == [
                [("", f"Move from {value}."), ("", f"The ? operator receives the value moved from {value}."),
                 ("If the result is Err, ", "? returns an error to the caller.")],
                [("", f"Move from {value}."), ("", f"Pass the value moved from {value} to the ? operator."),
                 ("If the result is Err, ", "? returns Err.")]]
        return (p and path == p.removesuffix(", ") + " and ? fails, " and prior == [
            [(p, f"move from {value}."), (p, f"the ? operator receives the value moved from {value}.")],
            [(p, f"move from {value}."), (p, f"pass the value moved from {value} to the ? operator.")]])
    paths = [h for h, _ in later[0]]
    return ((paths == [""] and path in ("", "On each pass, ")
             or len(paths) == 2 and paths[0] == path == "When ? succeeds, "
             and re.fullmatch(r"When \? returns early on L[1-9][0-9]*, ", paths[1]))
            and later == [[(h, name + s) for h in paths] for s in (" goes out of scope.", " leaves scope.")])


def receipt(b, i, t, name, depth, parts, leave, moves):
    context = anchor(b, i, t, name, leave)
    if not context:
        return
    if any(b.events[j]["guard"] for j, _, _ in parts):
        key = t.m.binding
        for j in moves:
            a, z = b.site(j)["span"]
            use = only(r for r in b.d.hir["use"] if r[4] == b.owner and a <= r[0] < r[1] <= z
                       and r[5:7] == (key.start, key.stop) and r[-1] == key.name)
            if not use or use[:2] not in b.d.tokens.get(t.m.handle, ()):
                return
    full, brief = [], []
    separate = []
    e = b.events[i]
    replacing = e["replace"]
    p = e["place"]
    children_here = depth == 1 and parts and (leave or children(b, i))
    for j, suffix, index in parts:
        label = quote(name + suffix if suffix else "*" * depth + name)
        if children_here and index is not None and any(
                s.m.column == name + suffix and s.m.line == t.m.line for s in b.participants[p["local"]]):
            separate.append((j, index, suffix[1:]))
            continue
        if replacing:
            if b.events[j]["guard"]:
                return
            full.append("Rust drops the old value in " + label + r"(?: before replacing it)?\.")
            brief.append("[Oo]ld value in " + label + r" dropped\.")
        elif b.events[j]["guard"]:
            if depth == 1 and not suffix:
                full.append("Rust checks a drop flag and drops " + label + r" only if it still holds a value\.")
                brief.append(label + r" dropped if initialized\.")
            else:
                full.append("Rust checks a drop flag before dropping " + label + r"\.")
                brief.append(label + r" dropped (?:only )?if its flag is set\.")
        else:
            full.append("Rust drops " + label + (r"(?: here)?\." if depth == 1 else r" here\."))
            brief.append(label + r" dropped\.")
    for k in reversed(range(depth)):
        label = ("the old value in " if replacing else "") + quote("*" * k + name)
        full.append("Rust runs the Box destructor for " + label + (r"\." if replacing else r" here\."))
        brief.append("[Bb]ox destructor for " + label + r" runs\.")

    def attached(mark, words, start, size):
        # One heading for the entire sequence, or the same checked
        # heading repeated on each action. No change of path within it.
        if not context(mark, words, start, 1):
            return False
        return all(not words[j][0] or (words[j][0] == words[start][0] and context(mark, words, j, 1))
                   for j in range(start + 1, start + size))

    claim = t.match(full, brief, context=attached)
    hits = [claim] if claim else split(b, i, t, name, leave, full, brief)
    if not hits:
        return
    path = agreement(t, hits[0])
    if path in (None, "On this path, ") or leave and (not path or leave.residual and "?" not in path):
        return
    if claim:
        a, z = claim[1][0], claim[2][0]
        if any(t.words[0][a+k][0] != t.words[1][z+k][0] for k in range(len(full))):
            return
    for j in b.kind["DropSite"]:
        if j == i or b.events[j]["place"] != p:
            continue
        if written_row(b, j) == t.m.line and check_path(b, j, t.m, path):
            return
        for other in routes(b.d, b.raw).origins(b.events[j]["at"]):
            if other and other.line == t.m.line and check_path(b, j, t.m, path, other):
                return
    for child in separate:
        hit = (departing_child(b, i, t.m, name, path, leave, child) if leave
               else child_mark(b, i, t.m, name, path, *child))
        if not hit or not dot(b.d, b.by_target[hit[0]].m):
            return
        hits.append(hit)
    for target, *ranges in hits:
        t = b.by_target[target]
        if not neighbors(b, i, t, ranges, name, depth, path):
            return
        for words, (start, length) in zip(t.words, ranges, strict=True):
            if (any(head == "On this path, " for head, _ in words)
                    or any(words.count(item) != 1 for item in words[start:start+length])
                    or any("Box destructor" in text for _, text in words[:start]+words[start+length:])):
                return
    return hits


def run(b):
    for i in b.kind["DropSite"]:
        if b.rows[i]["rule"] or b.reasons[i] or not (chain := sequence(b, i)):
            continue
        depth, parts, moves = chain
        e = b.events[i]
        leave, = routes(b.d, b.raw).origins(e["at"])
        via, rows = list(moves), {}
        if e["replace"]:
            j = same_place(b, i)
            if leave or j is None or b.site(j)["span"] != b.site(i)["span"]:
                continue
            via.append(j)
        elif leave:
            j = only(b.peers(leave.write, WRITERS, dict(local=0, projection=[])))
            if j is None or leave.line == written_row(b, i):
                continue
            via.append(j)
            rows[leave.line] = "return destroying the Box"
        if citations := only(q for t, label in anchors(b, e["place"]["local"])
                             if (q := receipt(b, i, t, label, depth, parts, leave, moves))):
            b.record([i, *(j for j, _, _ in parts)], citations,
                     "normal payloads before ordered Box destructors", via=via, rows=rows)
