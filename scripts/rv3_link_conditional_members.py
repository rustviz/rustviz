"""Call result placed directly into one of the fields of a conditional let.

Two written calls can share their name, row and function glyph. Match
the operand to a specific HIR field and a particular receiving binding
before testing its arrow and dot.
"""
import re

from rv3_calls import call, logo
from rv3_contact import action, column, on_site
from rv3_link_arguments import writer
from rv3_link_offers import member
from rv3_link_reused_fields import STRING, new_string, read
from rv3_observe import only
from rv3_paths import check_path
from rv3_receipts import binding_end, inputs


def slots(b, i):
    e = b.events[i]
    s = e.get("aggregate")
    l = e["place"]["local"]
    if (not s or s["kind"] != "struct" or not b.v[l]["user"] or not b.root(l)
            or s["destructor"] or s["variant"] or s["constants"] or not s["adt"] == s["name"] == e["type"]
            or b.v[l].get("product_fields") != s["arity"] or e["place"]["projection"]
            or e["fields"] or e["unsize_slice"] or only(b.defs[l]) != i):
        return
    a, z = b.site(i)["span"]
    v = b.v[l]
    init = only(h for h in b.d.hir["initializer"] if h[4] == b.owner
                and h[0] <= a < z <= h[1] and list(h[10:12]) == v["source"]["span"])
    if (not init or v["source"]["macros"] or not v.get("pattern")
            or v["pattern"]["span"] != list(init[10:12])
            or not only(r for r in b.d.hir["leg"] if r[4] == b.owner and r[-1] in ("if", "else")
                        and r[0] <= a < z <= r[1])):
        return
    for p, j in (inputs(b, i) or {}).items():
        span = member(b, i, j)
        if not span or b.site(j) != b.site(i) or b.events[j]["fields"]:
            continue
        n = writer(b, j, list(span))
        if n is None or b.events[n]["k"] != "CallResult" or b.events[n]["type"] != STRING:
            continue
        fn = new_string(b, n, span)
        if (fn and b.scratch(b.events[n]["place"]["local"]) and b.events[n]["repr"] == b.events[j]["repr"]
                and b.events[n]["repr"]["glue"] and only(h for h in b.d.hir["application"]
                    if h[4] == b.owner and h[:2] == span) == call(b, n).written):
            yield l, init, j, p, n, fn


def arrows(b, i, j, c, label, t, cue):
    m = t.m
    fn = c.target()
    l = m.binding.local
    for a in b.overlays[1, l]:
        r = a.m
        if (r.role != "arrow" or r.endpoints != (None, m.handle) or r.symbols != (fn, m.symbols[0])
                or not r.hit or r.lane or not r.end == r.line == m.line
                or column(b, l, r, 1, field=True) != label
                or not all(on_site(b, q, r) and check_path(b, q, r, cue) for q in (c.result, i, j))
                or not only(u for u in b.lines[m.line] if u.m.endpoints == r.endpoints
                            and u.m.symbols == r.symbols and not u.m.lane and u.m.end == m.line and logo(c, u.m))):
            continue
        hit = read(action(b,a,m.binding), cue, [f"the value returned by {fn} moves to {label}."],
                   [f"move from {fn}’s result to {label}."])
        if hit:
            yield hit


def receipts(b, i, l, init, j, p, n, fn):
    name = b.root(l)
    field = b.events[i]["aggregate"]["fields"][p]
    label = name+"."+field
    c = call(b, n)
    for t in b.participants[l]:
        m = t.m
        key = m.binding
        if (m.role != "dot" or not m.hit or not key or m.lane or m.line != m.end
                or m.endpoints != (m.handle, None) or column(b, l, m, field=True) != label
                or (key.start, key.stop) != init[10:12] or b.d.decls.get(key) != init[6:10]
                or not only(h for h in b.d.hir["member"] if h[:2] == init[10:12] and h[4] == b.owner
                            and h[5] == p and str(h[6]) == field)
                or not only(h for h in b.d.hir["definition"] if h[:2] == init[10:12]
                            and h[4] == b.owner and h[-1] == name)):
            continue
        root = only(u for u in b.participants[l] if u.m.role == "dot" and u.m.binding == key
                    and column(b, l, u.m) == name and u.m.line == u.m.end == m.line and not u.m.lane
                    and init[10:12] in b.d.tokens[u.m.handle])
        if not root or m.symbols != (root.m.symbols[0]+"."+field, ""):
            continue
        t = action(b,t,key)
        cue = t.words[0][0][0] if t.words[0] else ""
        if (not re.fullmatch(r"(When \w+ is (true|false)|In the else branch), ", cue)
                or not all(on_site(b, q, m) and check_path(b, q, m, cue) for q in (n, i, j))):
            continue
        end = binding_end(b, i, key)
        if end == m.line and init[:2] == tuple(b.site(i)["span"]):
            a = c.written[0]
            if not only((x, y) for x, y in b.d.tokens[m.handle] if init[0] < x < y < a
                        and b.d.source[x:y].decode() == field and b.d.source[y:a].strip() == b":"):
                continue
            dot = read(t, cue, [f"{label} receives the result of {fn}."],
                       [f"store the result of {fn} in {label}."])
        elif end and m.line < end and field == str(p):
            line = only(k for k, row in b.d.physical.items() if row == end)
            if not line or not only(h for h in b.d.hir["leg"] if h[4] == b.owner and h[7:9] == init[:2]
                                   and h[0] <= c.written[0] < c.written[1] <= h[1]):
                continue
            close = f" once the let ends on L{line}."
            dot = read(t, cue, [f"{label} owns a String moved from {fn}’s result"+close,
                                f"This prepares the result of {fn} for {label} before binding."],
                       [f"{label} gets a String from {fn} (moved)"+close,
                        f"{label} gets the result of {fn} at binding."])
        else:
            continue
        if dot and (arrow := only(arrows(b, i, j, c, label, t, cue))):
            yield [arrow, dot]


def conditional_members(b):
    if not any("’s result to " in t.m.words[1] for t in b.target if t.m.role == "arrow"):
        return
    for i in b.kind["Assignment"]:
        for slot in slots(b, i):
            _, _, j, _, n, _ = slot
            proof = only(receipts(b, i, *slot))
            if proof:
                b.record([n, j], proof, "conditional struct field receives a call result", via=[i])
