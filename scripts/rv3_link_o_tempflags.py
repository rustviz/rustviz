"""Conditional destruction of a temporary borrowed in one arm.

A common closing brace may have several indistinguishable drop
sentences. Follow each handle back to the written initializer and
the selected arm, then check the actual normal histories and the
separate switch introduced by drop elaboration.
"""
import re

from rv3_borrows import edge_matches, erased, issue_store, issued
from rv3_boundaries import edges
from rv3_calls import call, logo
from rv3_contact import resolved_use
from rv3_inventory import region_points
from rv3_link_branch_ends import decision
from rv3_link_index_receivers import same_loan
from rv3_destruction import verify_retained
from rv3_link_o_projections import binding
from rv3_link_o_tempends import checked
from rv3_observe import READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_receipts import inputs


def histories(b, e, w, j, fork, arm):
    """Match each recorded suffix, including suffixes after the join."""
    end = e["at"][0]
    write = b.events[w]["at"][0]
    read = b.events[j]["at"][0]
    todo = [(0,)]
    paths = {}
    for _ in range(128):
        if not todo:
            break
        path = todo.pop()
        k = path[-1]
        if k in path[:-1] or not checked(b, k):
            return False
        if k == end:
            if fork not in path[:-1]:
                return False
            chosen = path[path.index(fork)+1] == arm
            if (chosen != (write in path) or chosen != (read in path)
                    or chosen and not path.index(fork) < path.index(write) < path.index(read) < len(path)-1):
                return False
            paths[path] = chosen
        else:
            for dest, offset in b.blocks[k]["targets"]:
                if offset:
                    return False
                if not b.blocks[dest]["cleanup"]:
                    todo.append((*path, dest))
    if todo or set(paths.values()) != {False, True}:
        return False
    seen = set()
    for a in e["arrivals"]:
        suffix = tuple(a["via"])
        states = {v for path, v in paths.items() if path[-len(suffix):] == suffix}
        if (not states or len(suffix) < 2 or suffix in seen or a["parts"]
                or a["root"] != (True in states) or a["any"] != a["root"]
                or a["whole"] != (states == {True}) or a["absent"] != (False in states)):
            return False
        seen.add(suffix)
    return all(path[-2:] in seen for path in paths) and all(s[1:] in seen for s in seen if len(s) > 2)


def flagged(b, i):
    e = b.events[i]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    at = e["at"]
    w = only(b.defs[l])
    if (p["projection"] or not b.scratch(l) or v["ref"] or not v["needs_drop"] or v["copy_type"]
            or e["replace"] or not e["tracked"] or not e["drop_live"] or not e["glue"]
            or not e["normal"] or b.blocks[at[0]]["end"] != at or outcomes(b, at[0])
            or not [p] == e["absent"] == e["initialized"] == e["glue_paths"]
            or edges(b, at) != [tuple(e["normal"])] or not checked(b, e["normal"][0])
            or w is None or b.events[w]["place"] != p or b.events[w]["fields"]
            or b.site(w) != v["source"] or not b.events[w]["repr"]["glue"]
            or erased(b.events[w]["type"]) != v["ty"]
            or [int(u) for u in re.findall(r"'\?(\d+)", b.events[w]["type"])] != e["drop_origins"]):
        return
    graph = {g["bb"]: g for g in b.raw["runtime_graph"]}
    n = only(b.peers(at, "RuntimeDrop"))
    if n is None or b.rows[n]["rule"] or len(graph) != len(b.raw["runtime_graph"]):
        return
    r = b.events[n]
    g = r["guard"]
    kept = [k for k, bb in graph.items() if not bb["cleanup"] and bb["at"] == at
            and bb["op"] in ("box", "drop", "call")]
    if (not g or g["switch"] not in graph or g["on"] not in graph or g["off"] not in graph
            or r["variant_gate"] or r["saved"] or r["pointer"] or r["type"] != v["ty"]
            or kept != [g["on"]] or verify_retained(b, e, r, graph) != p):
        return
    node = graph[g["on"]]
    if (r["place"] != p or r["fields"] or b.site(n) != b.site(i)
            or r["runtime"] != [g["on"], 0] or node["flag"] or node["dispatch"] or node["box"]
            or len(graph[g["switch"]]["targets"]) != 2 or g["off"] == g["switch"]
            or any(k not in graph for k in node["targets"])
            or [k for k in node["targets"] if not graph[k]["cleanup"]] != [g["off"]]):
        return
    return w, n


def arm_of(b, i, w, j, case):
    _, yes, fork, arm, _ = case
    data = decision(b, fork, arm)
    if (not data or data[0] != case or not histories(b, b.events[i], w, j, fork, arm)
            or len(b.blocks[fork]["targets"]) != 2):
        return
    test, assign = data[1]
    copy = only(b.peers(b.events[assign]["at"], READS))
    if copy is None or b.events[assign]["op"] != "Use":
        return
    q = b.events[copy]
    l = q["place"]["local"]
    span = b.site(test)["span"]
    if (q["k"] != "Copy" or q["op"] != "Use" or q["type"] != "bool" or not q["copy_type"]
            or q["place"]["projection"] or b.v[l]["ty"] != "bool" or not b.v[l]["arg"]
            or not resolved_use(b, l, span, True) or b.site(assign) != b.site(test) or b.site(copy) != b.site(test)):
        return
    name = b.root(l)
    a, z = b.site(j)["span"]
    leg = only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[-1] == ("if" if yes else "else")
               and h[6] == int(not yes) and h[0] < a < z < h[1] and list(h[11:13]) == span)
    if not leg or leg[7:11] not in b.d.hir["if"]:
        return
    lane = f"{leg[5]}.{leg[6]}"
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:4] == leg[7:11])
    if (not init or b.d.legs.get((b.owner, lane)) != leg[:4] + leg[7:] or init[6:] not in b.d.hir["let"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (a, z))):
        return
    bound = b.d.by_definition.get((b.body, *init[10:12]))
    blocks = [h for h in b.d.hir["block"] if h[0] < init[6] < init[7] < h[1]]
    block = min(blocks, key=lambda h: h[1]-h[0], default=None)
    if (not block or b.site(i)["span"] != [block[1]-1, block[1]] or b.site(i)["line"] != block[3]
            or b.source(i) != "}" or not bound or not binding(b, bound, bound.local)
            or any(b.events[d]["k"] != "Parameter" for d in b.defs[l])):
        return
    head = "When " + name + " is true, " if yes else "In the else branch, "
    return head, lane, bound, init[3], [test, assign, copy]


def exact(t, head, long, short):
    if all(seq == [(head, s)] for seq, s in zip(t.words, (long, short), strict=True)):
        return t.match(quote(long), quote(short))


def call_origin(b, w, j, key, head, t):
    e = b.events[w]
    c = call(b, w)
    q = b.events[j]
    if (not c or not c.written or c.written[-1] != "call" or c.block.get("call_source") != "Normal"
            or not c.target() or c.target() not in c.names() or e["callee"] != c.target() or e["arity"] != 0
            or c.block["arguments"] or e["auto_ref"] or e.get("callable")
            or e["successor"] != q["at"] or b.definition(j) != w or q["place"] != e["place"] or q["fields"]
            or q["store"] != dict(local=key.local, projection=[])
            or b.v[key.local]["ty"] != "&" + erased(e["type"]) or b.source(j) != "&" + b.source(w)
            or t.m.lane or c.written[2] != c.written[3]):
        return
    name = c.target()
    last = exact(t, head, key.name + " receives an immutable reference to " + name + "’s result.",
                 name + "’s result borrowed for " + key.name + " (immutable).")
    src = only(u for u in b.target if u.m.role == "arrow" and u.m.endpoints[1] == t.m.handle)
    glyph = only(u.m for u in b.lines[t.m.line] if u.m.role == "fn" and u.m.endpoints == (None, t.m.handle))
    if not src or not glyph or not last:
        return
    m = src.m
    if (m.lane or m.handle or m.column or m.binding or not m.hit or m.line != m.end
            or m.line != t.m.line or m.endpoints[0] is not None
            or glyph.lane or not glyph.hit or glyph.line != glyph.end or not logo(c, glyph)
            or not b.d.on_branch(glyph) or glyph.symbols != m.symbols or m.symbols != (name, t.m.symbols[0])
            or not check_path(b, w, m, head)):
        return
    # The same call may occur twice on this row. Cross-check the
    # holder's own bound dot and the possible end on the unnamed
    # axis, even if both incoming captions have been exchanged.
    other = only(u for u in b.lines[t.m.line] if u.m.role == "dot" and u.m.binding == key)
    ends = only(k for k in b.kind["LoanEnd"] if edge_matches(b, j, k))
    if (not other or other.m.lane or not other.m.hit or other.m.line != other.m.end
            or other.m.column != key.name or b.binding(other.m, other.m.handle) != key
            or not check_path(b, j, other.m, head) or ends is None):
        return
    long = "the reference in " + key.name + " points to the result of " + name + " in a temporary."
    short = key.name + " refers to the result of " + name + " in a temporary."
    if any(seq.count((head, clause)) != 1 for seq, clause in zip(other.words, (long, short), strict=True)):
        return
    end = only(u for u in b.lines[b.site(ends)["line"]] if u.m.role == "dot" and u.m.handle == t.m.handle)
    points = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    edge = b.events[ends]
    target = name + "’s result created for " + key.name
    if (not end or end.m.lane or end.m.symbols != t.m.symbols or not check_path(b, ends, end.m, "")
            or not exact(end, "", "The checker stops tracking a possible immutable borrow of " + target + " here.",
                         "A possible immutable borrow of " + target + " ends.")
            or tuple(q["at"]) not in points or tuple(edge["at"]) not in points or tuple(edge["successor"]) in points):
        return
    first = exact(src, head, "this temporary receives the value returned by " + name + ".",
                  "this temporary holds " + name + "’s result.")
    if first:
        return [first, last], [ends]


def member_move(b, pack, first, member, issue, name):
    """Read the moved constructor from the first member, down to its literal."""
    e = b.events[pack]
    move = b.events[first]
    prod = e["aggregate"]
    site = b.site(pack)
    ctor = prod["name"]
    app = only(v for v in b.d.hir["application"] if v[:5] == member[:5])
    if (not app or app[10:] != (2, "call") or member[2] != member[3] or site["macros"] or site["lowering"]
            or site["span"] != site["callsite"] or site["line"] != member[2] or e["successor"]
            or ctor != prod["adt"] or e["type"].partition("<")[0] != ctor
            or prod["fields"] != ["0", "1"] or prod["variant"] != 0
            or app[6] != member[0] or b.d.source[app[6]:app[7]].decode() != ctor
            or e["place"] != move["place"] or move["ordinal"] != 0 or move["op"] != "Aggregate"
            or not b.scratch(e["place"]["local"]) or e["at"][0] != move["at"][0]
            or e["at"][1] >= move["at"][1] or not b.reaches(pack, first)):
        return
    arguments = sorted(v for v in b.d.hir["argument"] if v[4:6] == app[4:6])
    if len(arguments) != 2:
        return
    ref, tag = arguments
    if (ref[-1] != 0 or tag[-1] != 1 or list(ref[:2]) != b.site(issue)["span"]
            or ref[2:5] != tag[2:5] or tag[2:5] != app[2:5]
            or not app[7] < ref[0] < ref[1] < tag[0] < tag[1] < app[1]
            or not only(lit for lit in b.d.hir["literal"] if lit[:5] == tag[:5])):
        return
    digit = b.d.source[tag[0]:tag[1]].decode()
    written = ctor + "(&" + name + ", " + digit + ")"
    if re.fullmatch("[0-9]+", digit) and b.source(pack) == written:
        return written + " moves into temporary tuple field 0."


def tuple_input(b, first, h, t, head):
    """A tuple's incoming arrow may name the reference nested in field 0."""
    pack = b.definition(first)
    if pack is None:
        return
    e = b.events[pack]
    args = inputs(b, pack)
    product = e.get("aggregate")
    member = only(f for f in b.d.hir["member_expr"] if f[4:7] == (*h[4:6], 0))
    if (not member or list(member[:2]) != b.site(pack)["span"] or not args or set(args) != {0}
            or product["kind"] != "struct" or not product.get("destructor") or product["constants"] != [1]
            or product["arity"] != 2 or b.events[first]["type"] != e["type"] or not e["repr"]["glue"]):
        return
    read = args[0]
    store = b.definition(read)
    if (store is None or b.events[read]["k"] != "Move" or not b.events[read]["move_out"]
            or b.events[read]["type"] != b.events[store]["type"]):
        return
    nested = issued(b, store)
    if nested is None:
        return
    inner = b.events[nested]
    l = inner["place"]["local"]
    tmp = only(b.defs[l])
    if (tmp is None or not b.scratch(l) or inner["place"]["projection"] != ["deref"]
            or inner["kind"] != "Shared" or not b.reaches(tmp, nested)):
        return
    issue = issued(b, tmp)
    if issue is None:
        return
    q = b.events[issue]
    base = q["place"]["local"]
    name = b.root(base)
    a, z = b.site(issue)["span"]
    if (q["kind"] != "Shared" or q["loan"] is None or not same_loan(b, q) or not name
            or q["place"]["projection"] or not member[0] < a < z < member[1]
            or not resolved_use(b, base, [a+1, z], True) or b.site(nested) != b.site(issue)):
        return
    arrow = only(u for u in b.target if u.m.role == "arrow" and u.m.endpoints[1] == t.m.handle)
    if not arrow:
        return
    m = arrow.m
    if (m.line != m.end or m.line != t.m.line or m.lane or m.handle or m.column or m.binding or not m.hit
            or m.symbols[1] != t.m.symbols[0] or not binding(b, b.binding(m, m.endpoints[0]), base)
            or not check_path(b, issue, m, head)):
        return
    hit = exact(arrow, head, "the immutable borrow of " + name + " starts here.",
                name + " borrowed (immutable).")
    moved = member_move(b, pack, first, member, issue, name)
    if hit and moved:
        return hit, [issue, tmp, nested, store, read, pack, first], moved


def tuple_origin(b, w, j, key, head, lane, end, t):
    e = b.events[w]
    q = b.events[j]
    a, z = b.site(w)["span"]
    h = only(h for h in b.d.hir["product_expr"] if h[4] == b.owner and h[:2] == (a, z))
    parts = inputs(b, w)
    if (t.m.lane != lane or b.d.stroke_lanes.get(t.m.id) != lane
            or not h or h[-2:] != ("tuple", 2) or h[2] != h[3]
            or not only(f for f in b.d.hir["field"] if f[4] == b.owner and f[6:10] == h[:4]
                        and f[-1] == 0 and f[:2] == (a, z+2))
            or e["aggregate"] != dict(kind="tuple", arity=2, constants=[1]) or not parts or set(parts) != {0}
            or q["place"]["projection"] != [dict(field=0)] or q["fields"] != ["0"]
            or b.source(j) != "&" + b.source(w) + ".0"):
        return
    r = b.events[parts[0]]
    dest = q["store"]["local"]
    ty = erased(r["type"])
    if (r["k"] != "Move" or r["copy_type"] or not r["move_out"] or r["place"]["projection"]
            or erased(e["type"]) != "(" + ty + ", i32)" or b.v[dest]["ty"] != "&" + ty
            or q["store"]["projection"] or b.v[key.local]["ty"] != "&" + ty):
        return
    if dest == key.local:
        full = key.name + " receives an immutable reference to the first field of a temporary tuple once the let ends on L" + str(end) + "."
        brief = "The first field of a temporary tuple borrowed for " + key.name + " (immutable)."
    elif b.scratch(dest):
        full = "The immutable borrow of the first field of a temporary tuple starts here."
        brief = "The first field of a temporary tuple borrowed (immutable)."
    else:
        return
    long = "this temporary now holds a tuple with 2 fields."
    short = "this temporary holds a tuple (2 fields)."
    origin = tuple_input(b, parts[0], h, t, head)
    if not origin:
        return
    arrow, via, moved = origin

    def receipt(state, borrow):
        if dest == key.local:
            return [(head, moved), ("", "T" + state[1:]), ("", borrow)]
        return [(head, state), ("", moved), ("", borrow)]

    if t.words == [receipt(long, full), receipt(short, brief)]:
        return [arrow, (t.target, [0, 3], [0, 3])], via


def receipts(b, i, w, j, arm):
    head, lane, key, end, tests = arm
    row = b.site(j)["line"]
    for t in b.lines[row]:
        m = t.m
        if (m.role != "dot" or m.line != m.end or not m.hit or m.binding or not m.column.startswith("(temporary")
                or not check_path(b, j, m, head) or not check_path(b, w, m, head)):
            continue
        drop = only(u for u in b.lines[b.site(i)["line"]] if u.m.role == "dot" and u.m.handle == m.handle)
        if (not drop or drop.m.lane or drop.m.binding or not drop.m.hit or drop.m.line != drop.m.end
                or drop.m.symbols != m.symbols or not check_path(b, i, drop.m, "")):
            continue
        close = exact(drop, "", "Rust checks a drop flag and drops this temporary only if it still holds a value.",
                      "This temporary dropped if initialized.")
        if not close:
            continue
        result = (call_origin(b, w, j, key, head, t) if b.events[w]["k"] == "CallResult"
                  else tuple_origin(b, w, j, key, head, lane, end, t))
        if result:
            cites, via = result
            yield [*cites, close], [*tests, *via]


def possible(b, j, a, key, t):
    """The join is possible, on the edge after the binding, on this arm only."""
    q = b.events[j]
    n = only(k for k in b.kind["LoanEnd"] if edge_matches(b, j, k))
    if n is None:
        return
    e = b.events[n]
    block, offset = e["at"]
    origin, start = q["at"]
    stop = b.blocks[origin]["end"][1]
    site = b.site(n)
    if (e["successor"] != [block, offset+1] or not checked(b, block) or outcomes(b, block)
            or len(b.pred[block, 0]) != 2 or edges(b, [origin, stop]) != [(block, 0)]
            or b.rows[n]["lane"] != "normal" or site.get("bound") != dict(local=key.local, projection=[])
            or site["span"] != site["callsite"] or site["macros"] or site["lowering"]
            or site["span"] != [key.start, key.stop] or site["line"] != key.line):
        return
    points = {(origin, p) for p in range(start, stop+1)} | {(block, p) for p in range(offset+1)}
    region = set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
    if (not points <= region or tuple(e["successor"]) in region
            or [p for p, loan in b.raw["region_exits"] if loan == q["loan"]] != [e["successor"]]):
        return
    h = t.m.handle
    end = only(u for u in b.lines[site["line"]] if u.m.role == "dot" and u.m.handle == h)
    if (not end or end.m.lane or end.m.symbols != t.m.symbols or not check_path(b, n, end.m, "")):
        return
    via = []
    dest = q["store"]["local"]
    extra = " created for " + key.name if dest == key.local else ""
    if dest != key.local:
        # The borrow into a scratch is distinct from the reborrow
        # that puts the other reference into the joined binding.
        k = only(k for k in b.users[dest] if b.events[k]["k"] == "Borrow")
        if k is None:
            return
        r = b.events[k]
        store = issue_store(b, k)
        if (r["kind"] != "Shared" or r["place"]["projection"] != ["deref"] or not b.reaches(a, k)
                or r["store"] != dict(local=key.local, projection=[]) or tuple(r["at"]) not in points
                or b.site(k) != b.site(j) or store is None or issued(b, store) != k):
            return
        via = [k, store]
    which = "a possible immutable borrow of the first field of a temporary tuple" + extra
    hit = exact(end, "", "The checker stops tracking " + which + " here.", "A" + which[1:] + " ends.")
    if hit:
        return n, hit, via


def axis(b, local, cites):
    """One unnamed handle, branch strokes on arm dots, main axis at the join."""
    d = b.d
    m = b.by_target[cites[-1][0]].m
    h = m.handle
    key = b.body, local
    if (not h or h not in d.axes or h in d.chosen or h in d.temp_bindings or d.declared.get(h)
            or key in d.iterators or d.temp_options.get(h) and key not in d.temp_options[h]
            or not d.columns.get(h, "").startswith("(temporary") or not m.symbols[0] or m.symbols[1]):
        return False
    header = only(u.m for u in b.target if u.m.handle == h and u.m.role == "header")
    if (not header or not header.hit or header.column != d.columns[h] or header.symbols != m.symbols
            or header.endpoints != (h, None) or header.binding or header.lane
            or m.symbols[0].split("@")[0] != header.column):
        return False
    for target, *spans in cites:
        t = b.by_target[target]
        x = t.m
        if (x.binding or b.binding(x, h) or not x.hit or x.line != x.end or not d.on_branch(x)
                or d.stroke_lanes.get(x.id, "") != x.lane
                or spans != [[0, len(seq)] for seq in t.words]):
            return False
        if x.role == "arrow":
            if x.endpoints[1] != h or x.symbols[1] != m.symbols[0]:
                return False
            continue
        if (x.role != "dot" or x.column != d.columns[h] or x.handle != h
                or x.endpoints != (h, None) or x.symbols != m.symbols):
            return False
        centers = {float(pt.get("cx")) for node in d.panel.iter()
                   if node.get("data-rv-id") == x.id and node.get("data-rv-kind") == "dot"
                   for pt in node.iter() if pt.get("cx") is not None}
        if len(centers) != 1 or not x.lane and d.axes[h] not in centers:
            return False
    return True


def claims(b, i):
    e = b.events[i]
    if (b.rows[i]["rule"] or not e["absent"] or not e["initialized"]
            or not (data := flagged(b, i))):
        return
    w, n = data
    users = b.users[e["place"]["local"]]
    if len(users) != 2 or users[1] != i:
        return
    j = users[0]
    q = b.events[j]
    case = only(outcomes(b, b.events[w]["at"][0]))
    if (not case or case[0] != "bool" or outcomes(b, q["at"][0]) != [case]
            or q["k"] != "Borrow" or q["kind"] != "Shared" or q["loan"] is None or not same_loan(b, q)
            or tuple(q["at"]) not in set(region_points(b.raw["indexed"].get(str(q["region"]), "")))
            or b.site(j)["line"] != b.site(w)["line"]):
        return
    a = issue_store(b, j)
    if (a is None or issued(b, a) != j or b.events[a]["auto_ref"]
            or any(b.site(k)["macros"] or b.site(k)["lowering"] or b.site(k)["span"] != b.site(k)["callsite"]
                   or b.rows[k]["lane"] != "normal" for k in (i, n, w, j, a))):
        return
    arm = arm_of(b, i, w, j, case)
    if not arm or not (result := only(receipts(b, i, w, j, arm))):
        return
    cites, via = result
    if not axis(b, e["place"]["local"], cites):
        return
    if b.events[w]["k"] == "Assignment":
        end = possible(b, j, a, arm[2], b.by_target[cites[1][0]])
        if end:
            k, hit, route = end
            if not any(b.rows[u]["rule"] for u in (j, k)):
                yield (j, k), [cites[1], hit], "temporary tuple field borrowed on one arm until the join", [w, a, i, n, *via, *route]
    elif not b.rows[j]["rule"]:
        yield (j,), cites[:2], "borrow of a call temporary in the selected arm", [w, a, i, n, *via]
    yield (i, n), cites, "conditional destruction on the originating temporary's axis", [w, j, a, *via]


def placed(b, indices, citations, via, maker):
    """Recheck the entire local proof at placement, without registering a binding."""
    if (not via or via[0] != maker or not 0 <= maker < len(b.events)
            or any(not 0 <= j < len(b.events) for j in indices)
            or any(e[0] not in b.by_target for e in citations)):
        return False
    kinds = tuple(b.events[j]["k"] for j in indices)
    if kinds == ("Borrow",):
        if b.events[maker]["k"] != "CallResult" or len(citations) != 2:
            return False
    elif kinds == ("Borrow", "LoanEnd"):
        if b.events[maker]["k"] != "Assignment" or len(citations) != 2:
            return False
    elif kinds != ("DropSite", "RuntimeDrop") or len(citations) != 3:
        return False
    l = b.events[maker]["place"]["local"]
    i = only(k for k in b.users[l] if b.events[k]["k"] == "DropSite")
    return (i is not None and axis(b, l, citations)
            and any(indices == ix and citations == cs and via == route for ix, cs, _, route in claims(b, i)))


def run(b):
    for i in b.kind["DropSite"]:
        if not b.reasons[i]:
            for ix, cites, reason, via in claims(b, i):
                if not any(b.reasons[k] for k in ix):
                    b.record(ix, cites, reason, via=via, temporary_arm=via[0])
