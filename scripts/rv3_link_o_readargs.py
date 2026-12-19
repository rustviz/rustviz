"""An exact input borrow received by a named parameter of a local call.

The caller supplies the referent, kind and position. Require an independent
name and position in the callee, even for a reference passed by value to a
type parameter. Two reads separated by reassignment need two receipts.
"""
import re
from collections import defaultdict
from html import unescape

from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_inventory import region_points
from rv3_lending import receiver_chain
from rv3_link_address import address_chain, formal, reaches_call
from rv3_link_deref import includes
from rv3_link_issuance import paired, reference, subject, unique_path
from rv3_link_o_dereferencing import direct, exact
from rv3_link_o_projections import binding
from rv3_link_o_repeated import linear
from rv3_link_o_repointed import pair
from rv3_link_o_subscripts import combined
from rv3_link_phases import input_call
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import LEND, only, quote
from rv3_paths import written_row
from rv3_results import parameter
from rv3_words import clauses


def recipient(b, c, pos):
    """Tie this ordinal to one parameter pattern and its debug binding."""
    fn = only((k, v) for k, v in b.d.bodies.items() if v["name"] == c.block["callee"])
    name = parameter(c, pos)
    if not fn or not name or not c.written or c.target() != c.function:
        return
    owner, raw = fn
    arg = raw["vars"][pos]
    debug = only(h for h in arg.get("names", ()) if h["place"] == dict(local=pos, projection=[]))
    pat = only(h for h in b.d.hir["parameter"] if h[4:] == (owner, pos - 1))
    if (not pat or not debug or not arg["user"] or debug["name"] != name
            or list(pat[:2]) != arg["source"]["span"] or debug["source"] != arg["source"]
            or b.d.source[pat[0]:pat[1]].decode() != name
            or only(k for k in c.args if parameter(c, k) == name) != pos):
        return
    return name + " in " + c.function, arg, raw


def by_value(b, raw, c, arg):
    """Verify an unsubstituted type parameter at this formal's HIR span."""
    if (arg["ref"] or arg["immutable_ref"] or arg["copy_type"] or not arg["needs_drop"]
            or not re.fullmatch(r"\w+", arg["ty"]) or raw["source"]["macros"]):
        return False
    x, y = raw["source"]["span"]
    start, stop = arg["source"]["span"]
    if not x < start < stop < y or raw["source"]["callsite"] != [x, y]:
        return False
    head = re.fullmatch(r"fn\s+" + re.escape(c.function) + r"\s*<([^<>]+)>\s*\(\s*",
                        b.d.source[x:start].decode())
    if not head or not re.match(r"\s*:\s*" + re.escape(arg["ty"]) + r"\s*\)", b.d.source[stop:y].decode()):
        return False
    params = [s.partition(":")[0].strip() for s in head[1].split(",")]
    return [v for v in params if not v.startswith("'")] == [arg["ty"]]


def through_field(b, i, a):
    """An inferred region for the shared referent of a reference field.

    The enclosing structure need not itself have a reference type. The
    final dereference is mandatory. Check the field number and spelling
    against the selected source binding in subject() as well.
    """
    e, store = b.events[i], b.events[a]
    l, k = e["place"]["local"], e["store"]["local"]
    steps = e["place"]["projection"]
    return (e["kind"] == "Shared" and e["loan"] is None and not b.v[l]["ref"]
            and len(steps) == 2 and steps[1] == "deref" and isinstance(steps[0], dict)
            and set(steps[0]) == {"field"} and len(e["fields"]) == 1
            and not e["store"]["projection"] and b.scratch(k)
            and b.v[k]["ref"] and b.v[k]["immutable_ref"] and b.v[k]["copy_type"]
            and erased(store["type"]) == b.v[k]["ty"] and b.v[k]["ty"].startswith("&") and not b.v[k]["ty"].startswith("&mut ")
            and store["auto_ref"] and not any(q["at"] == e["at"] for q in b.raw["loans"])
            and tuple(e["at"]) in region_points(b.raw["inferred"].get(str(e["region"]), "")))


def route(b, i):
    q = b.events[i]
    p, s = q["place"], b.site(i)
    v = b.v[p["local"]]
    a = issue_store(b, i)
    if (not b.root(p["local"]) or v["guard_ref"] or s["macros"] or s["lowering"]
            or s["span"] != s["callsite"] or a is None or issued(b, a) != i
            or not b.blocks[q["at"][0]]["real"] or b.blocks[q["at"][0]]["cleanup"]
            or only(b.peers(q["at"], LEND)) != i or b.events[a]["successor"] is not None
            or b.site(a) != s):
        return
    chain = receiver_chain(b, i, a)
    if not chain:
        return
    c, pos, seq, derefs = chain
    if derefs or len(seq) not in (3, 5):
        return
    move = b.events[seq[-1]]
    method = bool(c.block.get("method"))
    read = input_call(b, seq[-2], seq[-1])
    if (not read or read.result != c.result or c.written[-1] != ("method" if method else "call")
            or method and pos == 1 or c.block["arguments"][pos-1] != s
            or move["k"] != "Move" or not move["move_out"] or move["copy_type"] != (q["kind"] == "Shared")
            or move["fields"] or c.block["cleanup"] or not c.block["real"] or not c.block["checked"]
            or c.block["end"] != move["at"] or b.events[c.result]["at"] != move["at"]
            or b.events[c.result]["arity"] != len(c.block["arguments"])
            or not b.events[c.result]["successor"]
            or edges(b, move["at"]) != [tuple(b.events[c.result]["successor"])]
            or b.events[c.result]["callee"] != c.block["callee"] or not c.block["callee"]
            or written_row(b, c.result) != written_row(b, i)
            or not reaches_call(b, i, c) or not includes(b, i, c.result)
            or not (dest := recipient(b, c, pos))):
        return
    name, arg, raw = dest
    steps = p["projection"]
    if through_field(b, i, a):
        if len(seq) == 3 and formal(b, c, pos):
            return "field", name, seq, c
        return
    if reference(b, i) != a:
        return
    if len(seq) == 5:
        checked = address_chain(b, i, method=method)
        if (method and checked and checked[0].result == c.result and checked[1:] == (pos, tuple(seq))
                and formal(b, c, pos) and b.events[a]["auto_ref"]
                and all(b.rows[j]["rule"] == "C8" for j in seq[2:])):
            return "address", name, seq, c
        return
    if steps:
        if (steps in (["deref"], ["deref", "deref"]) and v["immutable_ref"]
                and v["ty"] == "&" * (len(steps) - 1) + b.v[q["store"]["local"]]["ty"]
                and b.events[a]["auto_ref"] and q["loan"] is None and formal(b, c, pos)):
            return ("successive" if len(steps) == 1 else "indirect"), name, seq, c
        return
    # For a bare type parameter the caller supplies the substituted
    # reference type, its exact Ref and its single move into this call.
    if (b.events[a]["auto_ref"] or q["loan"] is None or method or arg["ref"]
            or len(c.args) != 1 or pos != 1 or not by_value(b, raw, c, arg)
            or erased(move["type"]) != b.v[q["store"]["local"]]["ty"]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == s["span"])):
        return
    expected = ["&" + b.root(p["local"])] if q["kind"] == "Shared" else ["&mut", b.root(p["local"])]
    if b.source(i).split() == expected:
        return "address passed by value", name, seq, c


def seen(b, i, m):
    l = b.events[i]["place"]["local"]
    return (binding(b, m.binding, l) and anchored(b, m) and dot(b, i, m)
            and b.d.stroke_lanes.get(m.id, m.lane) == m.lane and subject(b, i, m))


def wording(b, i, kind, dest, label):
    action = "reborrow" if kind in ("successive", "address") else "borrow"
    label = "&" + label if kind == "address" else label
    phrase = action + " of " + label
    if b.events[i]["kind"] == "Shared":
        return dest + " receives an immutable " + phrase + ".", "Immutable " + phrase + " for " + dest + "."
    return dest + " receives a mutable " + phrase + ".", "Mutable " + phrase + " for " + dest + "."


def receipt(b, i, kind, dest):
    for t in b.participants[b.events[i]["place"]["local"]]:
        m = t.m
        if (not (label := seen(b, i, m)) or kind in ("field", "indirect") and not exact(b, i, m)):
            continue
        long, short = wording(b, i, kind, dest, label)
        hit = paired(b, i, t, quote(long), "[" + short[0] + short[0].lower() + "]" + quote(short[1:]))
        if (hit and all(words.count(words[j]) == 1 and words[j][0] != "On this path, "
                        for words, (j, _) in zip(t.words, hit[1:], strict=True))
                and (combined(b, hit) or identical(b, hit))):
            yield hit


def coincident(b, t):
    m = t.m
    mark = only(u.m for u in b.lines[m.line] if u.m.role == "call" and u.m.handle == m.handle)
    if (not mark or m.lane or mark.lane or not m.hit or not mark.hit or m.words != mark.words
            or mark.column != m.column or mark.binding != m.binding or mark.end != m.end
            or mark.endpoints != m.endpoints or mark.symbols != m.symbols
            or b.binding(mark, mark.handle) != m.binding):
        return
    circle, glyph = (only(el for el in b.d.panel.iter() if el.get("data-rv-id") == key) for key in (m.id, mark.id))
    if (circle is None or glyph is None or circle.tag.rsplit("}", 1)[-1] != "circle"
            or glyph.tag.rsplit("}", 1)[-1] != "use" or any(el.get("transform") or el.get("data-hash") != m.handle
                or b.d.physical.get(int(el.get("data-rv-line", 0))) != m.line for el in (circle, glyph))):
        return
    x, y = circle.get("cx"), circle.get("cy")
    if (not x or not y or (x, y) != (glyph.get("x"), glyph.get("y")) or float(x) != b.d.axes.get(m.handle)
            or float(y) + 5 != b.d.baselines.get(m.line)):
        return
    return circle, glyph


def identical(b, hit):
    """Sometimes the call and circle carry identical copies merged on hover."""
    t = b.by_target[hit[0]]
    nodes = coincident(b, t)
    return nodes and direct(b, hit) and all(nodes[0].get(key) == nodes[1].get(key)
                                           for key in ("data-tooltip-text", "data-tooltip-brief"))


def twice(b, t, texts):
    """The call glyph must itself contain both occurrences in both styles."""
    if not (nodes := coincident(b, t)):
        return
    circle, glyph = nodes
    positions = []
    for key, words, text in zip(("text", "brief"), t.words, texts, strict=True):
        slots = [j for j, (_, s) in enumerate(words) if s == text]
        if (len(slots) != 2 or any(p for p, _ in words)
                or list(clauses(unescape(glyph.get("data-tooltip-" + key, "")))) != [text, text]
                or text in unescape(circle.get("data-tooltip-" + key, ""))):
            return
        positions.append(slots)
    return [(t.target, [j, 1], [k, 1]) for j, k in zip(*positions, strict=True)]


def doubles(b, l, row, group):
    if len(group) != 2:
        return
    (dest, a, c), (other, z, d) = sorted(group, key=lambda u: b.site(u[1][0])["span"])
    i, j = a[0], z[0]
    if (dest != other or c.block["callee"] != d.block["callee"] or c.result == d.result
            or b.events[i]["store"] == b.events[j]["store"] or b.events[i]["region"] == b.events[j]["region"]
            or len(c.args) != 1 or len(d.args) != 1 or c.written[1] >= d.written[0]
            or not linear(b, c.result, j) or not linear(b, i, d.result)):
        return
    uses = [only(b.peers(b.events[n]["at"], "ReferenceLastUse", dict(local=l, projection=[]))) for n in (i, j)]
    if None in uses or not (defs := pair(b, *uses, l)) or not {i, j}.issubset(defs):
        return
    for t in b.participants[l]:
        m = t.m
        if (m.line != row or not (label := seen(b, i, m)) or seen(b, j, m) != label
                or not all(exact(b, u, m) and unique_path(b, u, m, "", distinguished={i, j}) for u in (i, j))):
            continue
        refs = twice(b, t, wording(b, i, "successive", dest, label))
        if refs and all(b.conclusions[k][1] == [refs[0]] for n in (i, j) for k in b.reasons[n]):
            via = [*a[1:], c.result, *z[1:], d.result, *uses, *defs]
            yield [i, j], refs, list(dict.fromkeys(u for u in via if u not in (i, j)))


def run(b):
    groups = defaultdict(list)
    for i in b.kind["Borrow"]:
        if b.rows[i]["rule"] or not (claim := route(b, i)):
            continue
        kind, dest, seq, call = claim
        if kind == "successive":
            groups[b.events[i]["place"]["local"], written_row(b, i)].append((dest, seq, call))
        elif not b.reasons[i] and (hit := only(receipt(b, i, kind, dest))):
            b.record([i], [hit], "named input borrow via " + kind, via=[*seq[1:], call.result])
    for (l, row), group in groups.items():
        if found := only(doubles(b, l, row, group)):
            b.record(found[0], found[1], "successive inputs from a reassigned reference", via=found[2])
