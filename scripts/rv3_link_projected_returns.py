"""A field or boxed value moves directly to this body's return place.

The value crossing the arrow is a projection. Verify the source dot
on its own column and the definition and use on the root column.
"""
from rv3_borrows import erased
from rv3_contact import access_name, field_at, on_site
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import check_path, outcomes
from rv3_transfers import noncopy, using


def transfer(b, i):
    w = b.events[i]
    v = b.v[0]
    if (w["place"] != dict(local=0, projection=[]) or w["k"] != "Assignment" or w["successor"] is not None
            or only(b.peers(w["at"], "Assignment")) != i
            or w["fields"] or w["unsize_slice"] or w["auto_ref"] or v["copy_type"] or v["ref"]
            or v["ty"] != erased(w["type"]) or v["needs_drop"] != w["repr"]["glue"]):
        return
    n = using(b, i)
    if n is None:
        return
    r = b.events[n]
    s = b.site(i)
    p = r["place"]
    l = p["local"]
    src = b.v[l]
    if (not noncopy(r) or len(r["move_out"]) != 1 or not b.root(l) or not p["projection"]
            or src["ref"] or src["copy_type"] or src["guard_ref"] or not src["needs_drop"]
            or w["type"] != r["type"] or w["repr"] != r["repr"] or b.site(n) != s
            or s["macros"] or s["lowering"] or s["span"] != s["callsite"]
            or only(j for j in b.users[l] if b.events[j]["k"] == "Move"
                    and b.events[j]["place"] == p and b.site(j)["line"] == s["line"]) != n):
        return
    return n


def source(b, n, m):
    e = b.events[n]
    l = e["place"]["local"]
    path = e["place"]["projection"]
    h = m.endpoints[0]
    key = b.binding(m, h)
    name = access_name(b, n, m, 0)
    x, z = b.site(n)["span"]
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and x <= u[0] < u[1] <= z)
    if (not key or not name or key.body != b.body or key.local != l or not use
            or not key.name == use[-1] == b.root(l) or (key.start, key.stop) != use[5:7]
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or not only(r for r in b.d.hir["definition"] if r[4] == b.owner and r[:2] == use[5:7]
                        and r[-1] == key.name)):
        return
    root = only(a for a in b.d.tokens if b.d.columns.get(a) == key.name and b.binding(m, a) == key
                and use[:2] in b.d.tokens[a] and use[5:7] in b.d.tokens[a])
    if not root:
        return
    ty = b.v[l]["ty"]
    if path == ["deref"]:
        # A local Box in tail position has its own allocation and
        # partial-move proof. Never bypass that proof if its state
        # line is damaged. Read parameters at an explicit return or
        # a selected branch, including the path on both marks.
        if (not b.v[l]["arg"] or b.defs[l]
                or only(i for i in b.kind["Parameter"] if b.events[i]["place"] ==
                        dict(local=l, projection=[])) is None):
            return
        if not outcomes(b, e["at"][0]) and not only(
                stmt for stmt in b.d.hir["stmt"] if stmt[0] < x < z < stmt[1]
                and b.d.source[stmt[0]:x].strip() == b"return" and b.d.source[z:stmt[1]] == b";"):
            return
        if (h != root or e["fields"] or ty != "std::boxed::Box<"+erased(e["type"])+">"
                or use[0] != x+1 or use[1] != z or b.source(n) != "*" + key.name or name != b.source(n)):
            return
    elif len(path) == 1 and isinstance(path[0], dict) and set(path[0]) == {"field"}:
        label = field_at(b.d.members[key], (path[0]["field"],))
        part = only(u for u in b.d.hir["field"] if u[4] == b.owner and u[:2] == (x, z))
        if (not label or not part or part[6:8] != use[:2] or str(part[-1]) != label
                or use[0] != x or e["fields"] != [label] or h == root
                or (use[1]+1, z) not in b.d.tokens[h] or name != key.name+"."+label
                or b.source(n) != name or b.d.columns.get(h) != name):
            return
    else:
        return
    symbol = m.symbols[0]
    suffix = "" if h == root else name[len(key.name):]
    if (symbol.split(".")[0].partition("@")[0] == key.name
            and symbol == symbol.split(".")[0]+suffix):
        return key, name


def arrow(b, n, t, name):
    e = b.events[n]
    if not all(t.words):
        return
    cue = t.words[0][0][0]
    if (cue == "On this path, " or not check_path(b, n, t.m, cue)
            or bool(outcomes(b, e["at"][0])) != bool(cue)):
        return
    text = ("move" if cue else "Move")+f" from {name} to the return value."
    ty = erased(e["type"])
    kind = "tuple" if ty.startswith("(") else ty.split("::")[-1]+" value"
    more = (f"This {kind} isn’t Copy.", f"{name} has a non-Copy type.")
    if (len(t.words[0]) != len(t.words[1]) or not all(
            seq == [(cue, text)] or seq == [(cue, text), ("", suffix)]
            for seq, suffix in zip(t.words, more, strict=True))):
        return
    return cue


def giving(b, n, t, name, cue):
    if not check_path(b, n, t.m, cue):
        return
    # Each form explicitly names the caller or the return value.
    options = [
        (f"The caller receives ownership of {name} on return.", f"Give the caller ownership of {name}."),
        (f"This provides the value moved from {name} for the return value.",
         f"The value moved from {name} supplies the return value."),
        (f"The return value receives the value moved from {name}.",
         f"Store the value moved from {name} in the return value."),
    ]
    for ex, br in options:
        spans = []
        for seq, text in zip(t.words, (ex, br), strict=True):
            if cue:
                text = text[:1].lower()+text[1:]
            j = only(k for k, part in enumerate(seq) if part == (cue, text))
            spans.append(j)
        if spans[0] is not None and spans[0] == spans[1]:
            yield t.target, [spans[0], 1], [spans[1], 1]


def proof(b, n):
    l = b.events[n]["place"]["local"]
    for t in b.overlays[0, l]:
        m = t.m
        if (m.role != "arrow" or m.line != m.end or m.lane or m.endpoints[1] is not None
                or m.symbols[1] != "caller" or not on_site(b, n, m)):
            continue
        found = source(b, n, m)
        if not found:
            continue
        key, name = found
        cue = arrow(b, n, t, name)
        if cue is None:
            continue
        u = only(w for w in b.lines[m.line] if w.m.role == "dot" and w.m.handle == m.endpoints[0])
        if (not u or u.m.binding != key or u.m.symbols != (m.symbols[0], "") or not dot(b, n, u.m)):
            continue
        hit = only(giving(b, n, u, name, cue))
        if hit:
            yield [(t.target, [0, 1], [0, 1]), hit]


def projected_returns(b):
    if b.raw["kind"] not in ("AssocFn", "Fn"):
        return
    for i in b.defs[0]:
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        n = transfer(b, i)
        if n is None or b.rows[n]["rule"] or b.reasons[n]:
            continue
        hits = only(proof(b, n))
        if hits:
            b.record([n, i], hits, "return a moved field or the contents of a box")
