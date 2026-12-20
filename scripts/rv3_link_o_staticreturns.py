"""Return a reference into the allocation of a particular static.

Check the address constant and declaration body independently, then
the exact fields or array indices in that allocation. Follow every
Ref to the return slot or the sole field of a returned aggregate.
Only the original borrow into the static is named by this sentence.
"""
import re

from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_contact import on_site
from rv3_inventory import region_points
from rv3_link_offers import member
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_receipts import inputs
from rv3_static_access import address


def allocation(b, n):
    q = b.events[n]
    if q["loan"] is not None or not (origin := address(b, n)):
        return
    i, item = origin
    v = b.v[q["place"]["local"]]
    key = b.d.static_decls[item]
    body = b.d.bodies.get(item)
    if not body or not (decl := body.get("static_item")) or body["hidden_owner"]:
        return
    token = decl["token"]
    mut = decl["mutable"]
    ty = body["vars"][0]["ty"]
    e = b.events[i]
    site = b.site(i)
    if (key.local or key.body != item or body["body"] != item or key.name != decl["name"]
            or not body["kind"].startswith("Static ") or v["item_path"] != body["name"]
            or ("mutability: Mut," if mut else "mutability: Not,") not in body["kind"]
            or token["macros"] or token["span"] != [key.start, key.stop] or token["span"] != token["callsite"]
            or decl["item"]["macros"] or not decl["item"]["span"][0] <= key.start < key.stop <= decl["item"]["span"][1]
            or b.d.source[key.start:key.stop].decode().removeprefix("r#") != key.name
            or e["k"] != "Assignment" or e["successor"] or e["fields"] or site != v["source"]
            or not v["copy_type"] or v["ty"] != ("*mut " if mut else "&") + ty
            or erased(e["type"]) != v["ty"] or site["lowering"] or site["callsite"] != site["span"]
            or site["span"][0] >= site["span"][1] or not b.reaches(i, n)
            or q["kind"] != ("Mut { kind: Default }" if mut else "Shared")):
        return
    return i, body


def index(b, slot, span, ty, end):
    """A usize constant used by both sides of a checked array access."""
    shape = re.fullmatch(r"\[(.+); (\d+)\]", ty)
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index" and h[6:8] == span)
    k = only(b.defs[slot])
    if (not op or not shape or k is None or not b.scratch(slot) or b.v[slot]["ty"] != "usize"
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:4] == op[10:14])):
        return
    e = b.events[k]
    num = e.get("usize")
    if (num is None or num < 0 or num >= int(shape[2]) or e["op"] != "Use" or e["type"] != "usize"
            or not e["constant"] or e["place"]["projection"] or b.site(k)["macros"]
            or tuple(b.site(k)["span"]) != op[10:12] or b.source(k) != str(num)):
        return
    tests = {}
    for j in b.users[slot]:
        x = b.events[j]
        if x["k"] in ("ScopeEnd", "LoanEnd"):
            continue
        if (x["k"] != "Copy" or not x["copy_type"] or x["type"] != "usize" or x["place"] != e["place"]
                or not b.reaches(k, j) or tuple(b.site(j)["span"]) != op[:2] or x["op"] in tests):
            return
        tests[x["op"]] = j
    if set(tests) != {"Operator", "Assert"}:
        return
    a, z = tests["Operator"], tests["Assert"]
    cmp = only(b.peers(b.events[a]["at"], "Assignment"))
    check = only(b.peers(b.events[z]["at"], "Move"))
    if cmp is None or check is None:
        return
    pred = b.events[cmp]
    bb = b.blocks[b.events[z]["at"][0]]
    if (pred["operator"] != "Lt" or pred["type"] != "bool" or b.events[a]["ordinal"]
            or b.events[z]["ordinal"] != 2 or b.events[check]["ordinal"]
            or b.events[check]["op"] != "Assert" or b.events[check]["type"] != "bool"
            or not b.events[check]["move_out"] or b.definition(check) != cmp or sole(b, cmp) != check
            or bb["end"] != b.events[z]["at"] or bb["targets"] != bb["checked_targets"]
            or [t for t in bb["targets"] if not b.blocks[t[0]]["cleanup"]] != [[end, 0]]):
        return
    return num, op[:2], shape[1], [k, a, cmp, check, z]


def projected(b, n, i, body):
    q = b.events[n]
    path = q["place"]["projection"][1:]
    name = b.v[q["place"]["local"]]["item_path"]
    ty = body["vars"][0]["ty"]
    span = tuple(b.site(i)["span"])
    site = b.site(n)
    via = []
    if path == ["deref"]:
        if (q["fields"] or not ty.startswith("&") or ty.startswith("&mut ") or site != b.site(i)):
            return
        return "*" + name, ty[1:], via
    addr = only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == tuple(site["span"]))
    if not addr or not addr[0] < span[0] < span[1] <= addr[1]:
        return
    if path and isinstance(path[0], dict) and "field" in path[0]:
        init = only(e for e in body["events"] if e["k"] == "Assignment" and e["place"] == dict(local=0, projection=[]))
        field = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == span and h[1] == addr[1])
        if not init or init["op"] != "Aggregate" or not field or len(path) != 1:
            return
        agg = init["aggregate"]
        num = path[0]["field"]
        if (not agg or agg["kind"] != "struct" or agg["adt"] != ty or agg["variant"]
                or not 0 <= num < len(agg["fields"]) or agg["fields"][num] != field[-1] or q["fields"] != [field[-1]]):
            return
        name += "." + field[-1]
        span = field[:2]
        ty = b.v[q["store"]["local"]]["ty"].removeprefix("&").removeprefix("mut ")
    elif q["fields"]:
        return
    else:
        if any(not isinstance(step, dict) or set(step) != {"index"} for step in path):
            return
        for pos, step in enumerate(path):
            end = b.events[n]["at"][0]
            if pos + 1 < len(path):
                following = only(b.defs[path[pos + 1]["index"]])
                if following is None:
                    return
                end = b.events[following]["at"][0]
            if not (data := index(b, step["index"], span, ty, end)):
                return
            value, span, ty, proof = data
            name += f"[{value}]"
            via.extend(proof)
    if span[1] == addr[1]:
        return name, ty, via


def store(b, j, ty, last):
    q = b.events[j]
    p = q["store"]
    v = b.v[p["local"]]
    a = issue_store(b, j)
    if a is None or p["projection"] or only(b.peers(q["at"], LEND)) != j or only(b.defs[p["local"]]) != a:
        return
    e = b.events[a]
    shared = q["kind"] == "Shared"
    if (v["ty"] != ty or erased(e["type"]) != ty or not v["ref"] or v["copy_type"] != shared
            or v["immutable_ref"] != shared or e["fields"] or e["successor"] or e["unsize_slice"]
            or b.site(j) != b.site(a) or b.site(j)["macros"] or b.site(j)["lowering"]
            or b.site(j)["span"] != b.site(j)["callsite"] or b.blocks[q["at"][0]]["cleanup"]
            or not b.blocks[q["at"][0]]["real"]):
        return
    if q["loan"] is None:
        # BorrowSet omits the compiler's dereference of a static
        # allocation, including the *mut pointer of static mut.
        if (not shared and not b.v[q["place"]["local"]].get("static")):
            return
        if any(r["at"] == q["at"] for r in b.raw["loans"]):
            return
        bucket = b.raw["inferred"]
    else:
        if issued(b, a) != j:
            return
        bucket = b.raw["indexed"]
    points = set(region_points(bucket.get(str(q["region"]), "")))
    k, pos = q["at"]
    if k == last[0] and pos <= last[1] and all((k, j) in points for j in range(pos, last[1] + 1)):
        return a


def delivery(b, n, ty, w):
    """Permit one linear chain of reborrows of exactly the same type."""
    e = b.events[w]
    end = b.blocks[e["at"][0]]["end"]
    chain = []
    j = n
    while j not in chain:
        a = store(b, j, ty, end)
        if a is None or not b.events[a]["auto_ref"]:
            return
        chain.extend([j, a])
        if a == w:
            return "", chain[1:]
        u = sole(b, a, {"Borrow", "Move"})
        if u is None:
            return
        r = b.events[u]
        if r["k"] == "Borrow":
            if (r["place"] != dict(b.events[a]["place"], projection=["deref"]) or r["fields"]
                    or r["kind"] != b.events[n]["kind"]):
                return
            j = u
            continue
        agg = e.get("aggregate")
        if (not agg or e["op"] != "Aggregate" or agg["arity"] != 1 or agg["constants"]
                or not r["move_out"] or r["type"] != b.events[a]["type"] or b.definition(u) != a
                or inputs(b, w) != {0: u} or member(b, w, u) != tuple(b.site(n)["span"])):
            return
        if agg["kind"] == "struct" and not agg["variant"] and len(agg["fields"]) == 1:
            part = "field " + agg["fields"][0] + " of the return value"
        elif (agg["kind"] == "enum" and agg["name"] == "Some" and agg["variant"] == 1
              and b.v[0]["ty"] == "std::option::Option<" + ty + ">"):
            part = "the Some payload of the return value"
        else:
            return
        return part, [*chain[1:], u, w]


def returned(b, n):
    root = allocation(b, n)
    w = only(b.defs[0])
    if not root or w is None or b.events[w]["k"] != "Assignment" or b.events[w]["place"]["projection"]:
        return
    i, body = root
    if not (data := projected(b, n, i, body)):
        return
    name, ty, proof = data
    shared = b.events[n]["kind"] == "Shared"
    result = delivery(b, n, ("&" if shared else "&mut ") + ty, w)
    if not result or name.startswith("*") and not result[0]:
        return
    dest, chain = result
    via = [i, *proof, *chain]
    row = written_row(b, n)
    x, y = b.site(n)["span"]
    a, z = b.site(w)["span"]
    last = b.events[w]["at"][0]
    for k, bb in enumerate(b.blocks):
        if bb["cleanup"]:
            continue
        count = sum(not b.blocks[s[0]]["cleanup"] for s in bb["targets"])
        if (not bb["real"] or not bb["checked"] or bb["targets"] != bb["checked_targets"]
                or count != (0 if k == last else 1)):
            return
    if (not a <= x < y <= z or (a, z, row, row) not in b.d.hir["tail"]
            or not only(h for h in b.d.hir["body"] if h[4] == b.owner and h[0] <= a < z <= h[1])):
        return
    t = only(t for t in b.lines[row] if t.m.symbols == ("↩", ""))
    if not t:
        return
    m = t.m
    if (not m.hit or m.role != "fn" or m.handle or m.lane or m.binding or m.column or m.endpoints != (None, None)
            or m.line != m.end or any(len(seq) != 1 or seq[0][0] for seq in t.words)
            or any(not on_site(b, k, m) or outcomes(b, b.events[k]["at"][0]) or not check_path(b, k, m, "")
                   for k in [n, *via])):
        return
    mode = "an immutable" if shared else "a mutable"
    phrase = mode + " reference to "
    if dest:
        hit = t.match(quote(dest[0].upper() + dest[1:] + " receives " + phrase + name + "."),
                      quote("Store " + phrase + name + " in " + dest + "."))
    else:
        item = "the static " if shared and b.events[n]["place"]["projection"] == ["deref"] else ""
        hit = t.match(quote("This returns " + phrase + item + name + "."),
                      quote("The function returns " + phrase + name + "."))
    if hit:
        return hit, via


def run(b):
    if not b.d.static_decls or b.owner != b.body or b.raw["kind"] not in ("Fn", "AssocFn"):
        return
    for n in b.kind["Borrow"]:
        if not b.rows[n]["rule"] and not b.reasons[n] and (found := returned(b, n)):
            hit, via = found
            b.record([n], [hit], "address of a static in the returned reference", via=via, unbound="fn")
