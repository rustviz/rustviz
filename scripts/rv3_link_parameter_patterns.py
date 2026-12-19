"""Parameter receipts on multiline signatures and destructuring patterns."""
import re
from bisect import bisect_right

from rv3_borrows import erased, issued
from rv3_boundaries import edges
from rv3_contact import anchors, column, indefinite, on_site
from rv3_destruction import single_runtime
from rv3_inventory import region_points
from rv3_link_numbered import pattern, uncued
from rv3_observe import LEND, READS, only, quote
from rv3_products import field_of
from rv3_transfers import noncopy, tuple_fields, using


def binding(b, l, site):
    a, z = site["span"]
    name = b.root(l)
    if not name or site["macros"] or site["span"] != site["callsite"]:
        return
    token = only(h for h in b.d.hir["definition"] if h[4] == b.body
                 and a <= h[0] < h[1] == z and h[-1] == name)
    if not token or b.d.source[a:token[0]].strip() not in (b"", b"mut", b"ref", b"ref mut"):
        return
    key = b.d.by_definition.get((b.body, *token[:2]))
    if key and key.local == l and key.name == name:
        return key


def signature(b, n, m):
    """A caller arrow to an async function is external to its future body."""
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    v = b.v[l]
    fn = b.raw["source"]
    site = v["source"]
    if (b.raw["kind"] != "Fn" or q["k"] != "Parameter" or q["at"] != [0, 0] or p["projection"]
            or not v["arg"] or not v["user"] or only(b.peers([0, 0], "Parameter", p)) != n
            or v.get("pattern") != site or not m.hit or m.lane or m.line != m.end or m.line != fn["line"]
            or fn["macros"] or fn["span"] != fn["callsite"] or site["line"] < m.line
            or v["ref"] != v["ty"].startswith("&")
            or v["ref"] and (v["immutable_ref"] == v["ty"].startswith("&mut ")
                           or v["copy_type"] != v["immutable_ref"])):
        return
    d = b.d
    a, z = fn["span"]
    x, y = site["span"]
    hdr = only(h for h in d.hir["parameter"] if h[4:] == (b.body, l - 1))
    body = only(h for h in d.hir["body"] if h[4] == b.body)
    key = binding(b, l, site)
    if (not key or not a < x < y <= z or not hdr or hdr[:4] != (x, y, key.line, key.line)
            or bisect_right(d.offs, a) != m.line or not body or z > body[0] or d.source[z:body[0]].strip()
            or site["line"] != key.line):
        return
    name = key.name
    if m.role == "dot" and m.endpoints == (m.handle, None) and column(b, l, m) == name:
        h = m.handle
    elif (m.role == "arrow" and m.endpoints[0] is None and m.symbols[0] == "caller"
          and m.symbols[1].partition("@")[0] == name):
        h = m.endpoints[1]
    else:
        return
    if (not h or d.columns.get(h) != name or (key.start, key.stop) not in d.tokens.get(h, ())
            or only(r for r in d.declared[h] if r.body == b.body) != key):
        return
    if site["line"] > m.line:
        if b.binding(m, h) == key and not site["lowering"]:
            return name
    elif (site["lowering"] == ["Desugaring(Async)"] and m.role == "arrow" and not m.binding
          and b.binding(m, h) is None and len(d.declared[h]) == 2):
        # The compiler repeats the argument's binding in a generated
        # closure. Only the outer function has this HIR parameter.
        second = only(r for r in d.declared[h] if r.body != b.body)
        if (second and (second.start, second.stop) == (key.start, key.stop)
                and d.bodies[second.body]["kind"] == "Closure"
                and tuple(d.bodies[second.body]["source"]["span"]) == body[:2]
                and only(r for r in d.hir["parameter"] if r[:2] == (x, y)) == hdr):
            return name


def named(b, n):
    l = b.events[n]["place"]["local"]
    row = b.raw["source"]["line"]
    for t in b.lines[row]:
        name = signature(b, n, t.m)
        if not name:
            continue
        intro = quote(name + " receives " + indefinite(b.v[l]))
        hit = t.match(intro + r" from the caller\.", intro + r"\.", context=uncued)
        if hit and all(seq.count(seq[j]) == 1 for seq, (j, _) in zip(t.words, hit[1:], strict=True)):
            b.record([n], [hit], "receipt on the enclosing function signature",
                     signature=n, rows={row: "start of compiler signature containing this parameter"})
            return


def path(b, i, n, ty):
    """Read the projection in order from the argument to this binding."""
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    v = b.v[l]
    route = p["projection"]
    base = "argument " + str(l)
    if l != b.events[i]["place"]["local"] or not route:
        return
    if v["ref"]:
        if route[0] != "deref" or len(route) != 2 or "field" not in route[1]:
            return
        pos = route[1]["field"]
        types = tuple_fields(v["ty"].removeprefix("&").removeprefix("mut "))
        if types and pos in (0, 1) and q["fields"] == [str(pos)] and types[pos] == ty:
            return f"field {pos} behind " + base
        return
    if all(isinstance(s, dict) and "field" in s for s in route):
        fields = q["fields"]
        if (len(fields) != len(route) or not 0 <= route[0]["field"] < (v.get("product_fields") or 0)
                or any(f.isdecimal() and f != str(s["field"]) for f, s in zip(fields, route, strict=True))):
            return
        if len(fields) == 1:
            if v["ty"].startswith("("):
                types = tuple_fields(v["ty"])
                if not types or fields[0] not in ("0", "1") or types[int(fields[0])] != ty:
                    return
            return field_of(base, fields[0])
        if all(f.isidentifier() for f in fields):
            return "field " + ".".join(fields) + " of " + base
        return
    array = re.fullmatch(r"\[(.+); (\d+)\]", v["ty"])
    if not array or len(route) != 1 or not isinstance(route[0], dict) or q["fields"]:
        return
    count = int(array[2])
    if idx := route[0].get("constant_index"):
        pos = idx["offset"]
        if not idx["from_end"] and 0 <= pos < idx["min_length"] == count and ty == array[1]:
            return f"element {pos} of " + base
    if part := route[0].get("subslice"):
        a, z = part["from"], part["to"]
        if not part["from_end"] and 0 <= a < z <= count and ty == f"[{array[1]}; {z-a}]":
            return f"elements {a}..{z} of " + base


def rest(b, n, w):
    """An array rest pattern has no single MoveOut for the middle range.

    Check both ordinary moves bracketing this one and the complete
    partition. Also demand a retained whole array at its own destructor.
    """
    q = b.events[n]
    p = q["place"]
    l = p["local"]
    route = p["projection"]
    if (q["k"] != "Move" or q["copy_type"] or q["move_out"] or len(route) != 1
            or not isinstance(route[0], dict) or "subslice" not in route[0]):
        return
    mid = route[0]["subslice"]
    reads = sorted((j for j in b.users[l] if b.events[j]["k"] in READS | LEND), key=lambda j: b.events[j]["at"])
    if len(reads) != 3 or reads[1] != n or mid["from"] != 1 or mid["from_end"]:
        return
    length = mid["to"] + 1
    if length < 3:
        return
    pattern_site = b.v[l]["source"]
    a, z = pattern_site["span"]
    parts = []
    for r, pos in [(reads[0], 0), (reads[2], length - 1)]:
        e = b.events[r]
        j = only(b.peers(e["at"], "Assignment"))
        index = dict(from_end=False, min_length=length, offset=pos)
        if (not noncopy(e) or e["at"][0] or j is None or using(b, j) != r
                or e["place"]["projection"] != [dict(constant_index=index)] or not a < b.site(r)["span"][0] < z
                or b.v[b.events[j]["place"]["local"]].get("pattern") != pattern_site
                or not binding(b, b.events[j]["place"]["local"], b.site(r))):
            return
        parts.append(b.source(r))
    if ("".join(b.d.source[a:z].decode().split()) != f"[{parts[0]},{b.source(n)}@..,{parts[1]}]"
            or not b.site(reads[0])["span"][1] < b.site(n)["span"][0] < b.site(reads[2])["span"][0]):
        return
    drop = only(j for j in b.kind["DropSite"] if b.rows[j]["lane"] == "normal" and b.events[j]["place"] == w["place"])
    if drop is None:
        return
    runtime = single_runtime(b, drop)
    if runtime is not None and b.events[drop]["drop_live"] and b.events[runtime]["type"] == w["type"]:
        return [reads[0], reads[2], drop, runtime]


def supplied(b, i, n, j):
    q = b.events[n]
    w = b.events[j]
    k = w["place"]["local"]
    v = b.v[k]
    arg = b.events[i]["place"]["local"]
    site = b.site(j)
    a, z = b.v[arg]["source"]["span"]
    x, y = site["span"]
    if (q["at"][0] or b.defs[arg] or not a <= x < y <= z or not v["user"] or not b.root(k)
            or v.get("pattern") != b.v[arg]["source"] or v["source"] != site
            or w["place"]["projection"] or w["fields"] or w["auto_ref"] or w["unsize_slice"]
            or only(b.defs[k]) != j or erased(w["type"]) != v["ty"]):
        return
    key = binding(b, k, site)
    if not key:
        return
    if q["k"] in READS:
        if using(b, j) != n or erased(q["type"]) != v["ty"] or q["copy_type"] != v["copy_type"]:
            return
        via = []
        if q["k"] == "Move":
            if any(isinstance(step, dict) and "subslice" in step for step in q["place"]["projection"]):
                via = rest(b, n, w)
                if not via:
                    return
            elif not noncopy(q):
                return
        elif not q["copy_type"] or q["move_out"]:
            return
        goal = path(b, i, n, v["ty"])
        if goal:
            return key, q["k"] + " " + goal + " into " + key.name + ".", via
    if q["k"] == "Borrow":
        points = b.raw["indexed" if q["loan"] is not None else "inferred"]
        if (issued(b, j) != n or q["store"] != w["place"] or q["kind"] != "Shared"
                or not v["ty"].startswith("&") or tuple(q["at"]) not in region_points(points.get(str(q["region"]), ""))):
            return
        goal = path(b, i, n, v["ty"][1:])
        if goal:
            return key, key.name + " receives an immutable reference to " + goal + ".", []


def children(b, i, row):
    l = b.events[i]["place"]["local"]
    for n in b.users[l]:
        q = b.events[n]
        if q["k"] not in READS | LEND or not q["place"]["projection"]:
            continue
        w = only(b.peers(q["at"], "Assignment"))
        supplied_at = w is not None and supplied(b, i, n, w)
        if not supplied_at:
            continue
        key, text, via = supplied_at
        for t, name in anchors(b, key.local):
            m = t.m
            if (m.line != row or m.end != row or m.lane or not on_site(b, n, m)
                    or m.binding != key or m.endpoints != (m.handle, None) or name != key.name):
                continue
            tokens = b.d.tokens.get(m.handle, ())
            if ((key.start, key.stop) in tokens or any(h[4:7] == (b.owner, key.start, key.stop)
                    and h[:2] in tokens and h[-1] == key.name for h in b.d.hir["use"])):
                yield n, w, t, text, via


def single(t, text):
    phrase = quote(text)
    hit = t.match(phrase, phrase, context=uncued)
    if hit and all(seq.count(seq[j]) == 1 for seq, (j, _) in zip(t.words, hit[1:], strict=True)):
        return hit


def members(b, i, slot):
    pos, row, text = slot
    l = b.events[i]["place"]["local"]
    if b.raw["kind"] != "Fn" or pos != l or text == "_":
        return
    arg = b.v[l]
    direct = f"The caller passes {indefinite(arg)} as argument {pos}."
    for n, w, t, phrase, support in children(b, i, row):
        prep = single(t, direct)
        evidence = single(t, phrase)
        if not prep and evidence:
            prep = single(t, f"Argument {pos} comes from the caller.")
            if prep:
                prep = t.match([quote(f"Argument {pos} comes from the caller."), quote(phrase)],
                               [quote(f"Argument {pos} comes from the caller."), quote(phrase)], context=uncued)
        if prep and not b.reasons[i] and all(j == 0 for j, _ in prep[1:]):
            b.record([i], [prep], "numbered argument received at the pattern binding", via=[n, w])
        if not evidence:
            continue
        if b.events[n]["k"] == "Borrow":
            # The loan itself is read separately by the loan worker.
            ids, via = [w], [i, n]
        else:
            ids, via = [n, w], [i]
        if all(not b.rows[k]["rule"] and not b.reasons[k] for k in ids):
            b.record(ids, [evidence], "projected argument supplied to a pattern", via=via + support)
        if not arg["ref"] or not b.reasons[w]:
            continue
        end = only(b.peers(b.events[n]["at"], "CallerBoundary", b.events[i]["place"]))
        if end is None or b.reasons[end] or b.rows[end]["rule"]:
            continue
        e = b.events[end]
        last = single(t, "Last direct use of the incoming reference.")
        if (last and not e.get("imaginary") and not e.get("unused_entry")
                and edges(b, e["at"]) == [tuple(e["successor"])]
                and all(a + 1 == z for (a, _), (z, _) in zip(evidence[1:], last[1:], strict=True))):
            b.record([end], [evidence, last], "last direct argument use in the pattern", via=[i, n, w])


def parameters(b):
    for i in b.kind["Parameter"]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        if slot := pattern(b, i):
            members(b, i, slot)
        elif b.root(b.events[i]["place"]["local"]):
            named(b, i)
