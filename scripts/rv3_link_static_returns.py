"""Return a copy of an immutable or raw static place, or a reference to it.

The glyph is in the accessing function. Resolve the allocation first,
then check any integer bounds tests and field layout. A caption naming
the returned reference is no evidence for a distinct intermediate Ref.
"""
import re

from rv3_borrows import erased, issued
from rv3_contact import on_site
from rv3_link_builtin import checked
from rv3_link_deref import includes
from rv3_link_issuance import reference
from rv3_observe import only, LEND, READS
from rv3_paths import check_path, outcomes
from rv3_static_access import address
from rv3_transfers import using


def operand(b, i):
    w = b.events[i]
    site = b.site(i)
    if (w["op"] == "Use" and not w["auto_ref"] and (n := using(b, i)) is not None):
        r = b.events[n]
        if (r["k"] == "Copy" and r["copy_type"] and not r["move_out"] and b.site(n) == site
                and erased(r["type"]) == erased(w["type"]) and w["repr"] == r["repr"]):
            return n, []
    if w["op"] != "Ref" or not w["auto_ref"] or not b.v[0]["immutable_ref"]:
        return
    n = issued(b, i)
    if n is None:
        return
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    a = only(b.defs[l])
    if (e["kind"] != "Shared" or e["fields"] or p["projection"] != ["deref"] or not includes(b, n, i)
            or a is None or not b.scratch(l) or not b.reaches(a, n) or not b.site(a) == b.site(n) == site
            or only(j for j in b.users[l] if b.events[j]["k"] in READS | LEND) != n
            or b.events[a]["unsize_slice"] or not b.events[a]["auto_ref"] or b.v[l]["ty"] != b.v[0]["ty"]):
        return
    j = issued(b, a)
    if (j is not None and b.site(j) == site and b.events[j]["kind"] == "Shared"
            and b.events[j]["region"] != e["region"] and includes(b, j, i) and reference(b, j) == a
            and only(h for h in b.d.hir["address"] if h[4] == b.owner and list(h[:2]) == site["span"])):
        return j, [a, n]


def item(b, j, addr, ident):
    d = b.d
    u = d.bodies[ident]
    decl = u["static_item"]
    token = decl["token"]
    key = d.static_decls[ident]
    a = b.events[addr]
    l = a["place"]["local"]
    v = b.v[l]
    site = b.site(addr)
    ty = u["vars"][0]["ty"]
    mutable = decl["mutable"]
    if (not key or decl["nested"] or token["macros"] or key.body != ident or key.local != 0
            or not token["span"] == token["callsite"] == [key.start, key.stop]
            or not decl["name"] == key.name == d.source[key.start:key.stop].decode() == b.source(addr)
            or u["name"] != v["item_path"] or not site["span"] == site["callsite"] == v["source"]["callsite"]
            or site["lowering"] or v["source"]["macros"] or v["ref"] == mutable or v["immutable_ref"] == mutable
            or not v["copy_type"] or not v["ty"] == erased(a["type"]) == ("*mut " if mutable else "&")+ty
            or mutable and b.events[j]["k"] != "Copy"
            or a["k"] != "Assignment" or a["fields"] or a["unsize_slice"] or a["successor"] is not None
            or only(n for n in b.users[l] if b.events[n]["k"] in READS | LEND) != j):
        return
    return ty, u["name"]


def selected(b, j, addr, ident, ty, label):
    e = b.events[j]
    steps = e["place"]["projection"][1:]
    x, z = b.site(addr)["span"]
    ref = e["k"] == "Borrow"
    if b.site(j)["span"][0] != x-int(ref) or ref and b.d.source[x-1:x] != b"&":
        return
    bounds = []
    fields = []
    for k, step in enumerate(steps):
        if not isinstance(step, dict):
            return
        if set(step) == {"index"}:
            op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[6:8] == (x, z) and h[-1] == "index")
            arr = re.fullmatch(r"\[(.+); ([0-9]+)\]", ty)
            if not arr or not op or not x == op[0] < z < op[10] < op[11] < op[1]:
                return
            ty = arr[1]
            z = op[1]
            bounds.append((op, step["index"], int(arr[2])))
            label += "[" + b.d.source[slice(*op[10:12])].decode() + "]"
        elif set(step) == {"field"} and k == len(steps)-1:
            h = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == (x, z))
            layouts = {tuple(g["fields"]) for ev in b.d.bodies[ident]["events"]
                       if ev.get("type") == ty and (g := ev.get("aggregate")) and g["kind"] == "struct"}
            order = only(layouts)
            pos = step["field"]
            if (not order or not h or h[0] != x or not 0 <= pos < len(order)
                    or order[pos] != h[-1] or len(set(order)) != len(order)):
                return
            fields.append(h[-1])
            label += "." + h[-1]
            z = h[1]
        else:
            return
    if (e["fields"] != fields or z != b.site(j)["span"][1]
            or not fields and ("&" if ref else "")+ty != b.v[0]["ty"]):
        return
    keys = []
    entry = None
    for op, index, size in reversed(bounds):
        a = checked(b, j, op, index, size, entry=entry)
        if a is None or a in keys:
            return
        keys.append(a)
        entry = b.events[a]["at"][0]
    return label, keys


def proof(b, i):
    w = b.events[i]
    s = b.site(i)
    line = s["line"]
    x, z = s["span"]
    bb = b.blocks[w["at"][0]]
    if (w["k"] != "Assignment" or w["place"] != dict(local=0, projection=[]) or w["fields"]
            or w["successor"] is not None or w["unsize_slice"] or w["repr"]["glue"] or not b.v[0]["copy_type"]
            or b.v[0]["ty"] != erased(w["type"]) or only(b.peers(w["at"], "Assignment")) != i
            or s["macros"] or s["lowering"] or s["callsite"] != s["span"]
            or bb["targets"] or not bb["real"] or bb["cleanup"] or outcomes(b, w["at"][0])
            or not only(h for h in b.d.hir["body"] if h[4] == b.body and h[0] <= x < z <= h[1])
            or not only(h for h in b.d.hir["tail"] if h == (x, z, line, line))):
        return
    data = operand(b, i)
    if not data:
        return
    j, via = data
    resolved = address(b, j)
    if not resolved:
        return
    addr, ident = resolved
    decl = item(b, j, addr, ident)
    if not decl or not (path := selected(b, j, addr, ident, *decl)):
        return
    name, keys = path
    via.extend([j, addr, *keys])
    t = only(u for u in b.lines[line] if u.m.symbols == ("↩", ""))
    if (not t or t.m.role != "fn" or t.m.binding or t.m.handle is not None or t.m.column
            or t.m.endpoints != (None, None) or t.m.lane or t.m.end != line
            or not all(on_site(b, n, t.m) and check_path(b, n, t.m, "") for n in [i, *via])):
        return
    if w["op"] == "Use":
        ex = [f"This makes a copy of {name} for the caller.", f"This returns a copy of {name}."]
        br = [f"a copy of {name} prepared for return.", f"The function returns a copy of {name}."]
    else:
        title = "the static "+name if name == decl[1] else name
        ex = [f"This returns an immutable reference to {title}."]
        br = [f"The function returns an immutable reference to {name}."]
    if all(seq == [("", v) for v in expected] for seq, expected in zip(t.words, (ex, br), strict=True)):
        return (t.target, [0, len(ex)], [0, len(br)]), via


def static_returns(b):
    if not b.d.static_decls or b.body != b.owner or b.raw["kind"] not in ("Fn", "AssocFn"):
        return
    i = only(b.defs[0])
    if i is None or b.rows[i]["rule"] or b.reasons[i]:
        return
    if result := proof(b, i):
        hit, support = result
        b.record([i], [hit], "return a copy or reference from a resolved static place", via=support, unbound="fn")
