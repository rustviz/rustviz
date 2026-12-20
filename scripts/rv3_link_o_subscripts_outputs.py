"""Borrow an indexed subplace, then return a reborrow through scratch locals.

Only the first and last reference are stated. A static pointer, index
scratch slots and intermediate Refs supply the proof. A separate paired
clause can identify the cut of the indexing result as well.
"""
import re
from html import unescape
from rv3_arguments import sole
from rv3_borrows import erased, issued, issue_store
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, on_site
from rv3_inventory import loc, region_points
from rv3_link_branch_products import record
from rv3_link_deref import includes
from rv3_link_index import subscript
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_o_projections import binding
from rv3_link_o_tracking import tracked
from rv3_link_o_staticreturns import allocation, delivery, projected
from rv3_link_o_subscripts import combined
from rv3_link_o_subscripts_received import receiver
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import LEND, only, quote
from rv3_paths import check_path, outcomes, written_row
from rv3_static_access import address


def output(b, start, last):
    """The return store must be the tail, including any unsafe wrapper."""
    h = b.d.hir
    body = only(x for x in h["body"] if x[4] == b.owner)
    e = b.events[last]
    block = b.blocks[e["at"][0]]
    end = b.sites.get(loc(block["end"]))
    line = written_row(b, last)
    first = (*b.site(start)["span"], line, line)
    tail = (*b.site(last)["span"], line, line)
    a, z = tail[:2]
    x, y = first[:2]
    src = b.d.source
    if (not body or not body[0] < a <= x < y <= z < body[1]
            or h["block"].count(body[:4]) != 1 or h["tail"].count(tail) != 1 or h["tail"].count(first) != 1
            or src[body[0]:a].strip() != b"{" or src[z:body[1]].strip() != b"}"
            or written_row(b, start) != line or not end or end["macros"] or end["lowering"]
            or end["span"] != [body[1], body[1]] or end["callsite"] != end["span"]
            or block["end"][1] <= e["at"][1] or b.users[0] or b.defs[0] != [last]
            or any(q["k"] != "LoanEnd" and q["at"][0] == e["at"][0]
                   and q["at"][1] > e["at"][1] for q in b.events)):
        return False
    return (first == tail or a < x < y < z and h["block"].count(tail) == 1
            and src[a:x].split() == [b"unsafe", b"{"] and src[y:z].strip() == b"}")


def checked(b, last):
    """A single checked normal history from entry to the return slot."""
    k = b.events[last]["at"][0]
    trail = set()
    while k not in trail:
        block = b.blocks[k]
        if (not block["real"] or block["cleanup"] or not block["checked"]
                or block["targets"] != block["checked_targets"]):
            return False
        trail.add(k)
        if not k:
            return (not b.pred.get((0, 0))
                    and trail == {j for j, bb in enumerate(b.blocks) if not bb["cleanup"]})
        pred = only(b.pred.get((k, 0), ()))
        if (not pred or tuple(b.blocks[pred[0]]["end"]) != pred
                or edges(b, list(pred)) != [(k, 0)]):
            return False
        incoming = b.blocks[pred[0]]
        unwind = only(t for t in incoming["targets"] if b.blocks[t[0]]["cleanup"])
        if (not unwind or unwind[1] or len(incoming["targets"]) != 2
                or not b.blocks[unwind[0]]["checked"] or not b.blocks[unwind[0]]["real"]
                or b.blocks[unwind[0]]["targets"] or b.blocks[unwind[0]]["checked_targets"]):
            return False
        k = pred[0]
    return False


def actual(b, w):
    e = b.events[w]
    v = b.v[e["place"]["local"]]
    return (e["repr"] == dict(glue=False, plain=False) and not e["unsize_slice"]
            and not e["constant"] and not e["unit"] and not e["unit_literal"] and not e["ignored_let"]
            and e["aggregate"] is None and e["operator"] is None and e["input"] is None
            and e["usize"] is None and not v["static"] and not v["arg"] and not v["guard_ref"]
            and not v["user"] and not v["needs_drop"])


def chain(b, j, *, mutable, raw=False):
    """All the reborrows use the reference made by their predecessor."""
    v = b.v[0]
    if (b.raw["kind"] != "Fn" or len(b.defs[0]) != 1 or not v["ref"]
            or v["immutable_ref"] == mutable or v["copy_type"] == mutable):
        return
    start = j
    steps = []
    regions = set()
    while j not in steps:
        e = b.events[j]
        w = issue_store(b, j)
        l = e["store"]["local"]
        s = b.site(j)
        if (w is None or b.defs[l] != [w] or e["store"]["projection"]
                or b.v[l]["ty"] != v["ty"] or not b.v[l]["ref"]
                or b.v[l]["copy_type"] == mutable or b.v[l]["immutable_ref"] == mutable
                or e["kind"] != ("Mut { kind: Default }" if mutable else "Shared")
                or only(b.peers(e["at"], LEND)) != j or not includes(b, j, w)
                or s != b.site(w) or s["span"] != s["callsite"] or s["lowering"] or s["macros"]):
            return
        if (e["region"] in regions or not actual(b, w)
                or e["loan"] is not None and any(idx == e["loan"] for _, idx in b.raw["region_exits"])):
            return
        regions.add(e["region"])
        write = b.events[w]
        if (not write["auto_ref"] or write["fields"] or write["successor"] is not None
                or erased(write["type"]) != v["ty"] or write["place"] != e["store"]
                or any(b.rows[k]["lane"] != "normal" for k in (j, w))):
            return
        if raw and j == start:
            # A Ref through the raw mutable static address has no
            # BorrowSet id. Require the region at this exact Ref.
            if e["loan"] is not None or any(x["at"] == e["at"] for x in b.raw["loans"]):
                return
        elif (not same_loan(b, e) or issued(b, w) != j or (e["loan"] is not None) != mutable
              or l and reference(b, j) != w):
            return
        steps.extend([j, w])
        if not l:
            block = b.blocks[e["at"][0]]
            if (not block["real"] or block["cleanup"] or block["targets"] or block["checked_targets"]
                    or not only(t for t in b.d.hir["tail"] if t[:2] == tuple(s["span"]))):
                return
            if (j != start and checked(b, w) and output(b, start, w)
                    and delivery(b, start, v["ty"], w) == ("", steps[1:])):
                return steps
            return
        k = sole(b, w, {"Borrow"})
        if (k is None or not b.scratch(l) or not b.reaches(w, k) or not includes(b, j, k)
                or b.events[k]["place"] != dict(local=l, projection=["deref"]) or b.events[k]["fields"]):
            return
        if b.events[k]["at"][0] != e["at"][0] or b.events[k]["at"][1] <= e["at"][1]:
            return
        j = k


def static(b, j):
    r = b.events[j]
    l = r["place"]["local"]
    v = b.v[l]
    p = r["place"]["projection"]
    addr = only(b.defs[l])
    if (not v["static"] or v.get("thread_local", True) or addr is None or r["fields"]
            or len(p) < 2 or p[0] != "deref" or not b.reaches(addr, j)):
        return
    e = b.events[addr]
    item = v.get("item")
    body = b.d.bodies.get(v.get("item_body"))
    if (not item or not body or address(b, j) != (addr, body["body"])
            or e["op"] != "Use" or not e["constant"] or e["place"] != dict(local=l, projection=[])
            or erased(e["type"]) != v["ty"] or item != v["item_path"] or item != body["name"]
            or b.source(addr) != item or b.site(addr) != v["source"]):
        return
    mutable = r["kind"] != "Shared"
    ty = body["vars"][0]["ty"]
    if (v["ty"] != ("*mut " if mutable else "&") + ty
            or body["kind"] != "Static { safety: Safe, mutability: " + ("Mut" if mutable else "Not") + ", nested: false }"):
        return
    expr = tuple(b.site(addr)["span"])
    path = [addr]
    for part in p[1:]:
        if not isinstance(part, dict) or set(part) != {"index"}:
            return
        local = part["index"]
        k = only(b.defs[local])
        op = only(h for h in b.d.hir["operation"] if h[4] == b.owner and h[-1] == "index" and h[6:8] == expr)
        size = re.fullmatch(r"\[(.+); (\d+)\]", ty)
        if k is None or not op or not size or not b.reaches(k, j):
            return
        key = b.events[k]
        n = key["usize"]
        if (n is None or not 0 <= n < int(size[2]) or key["op"] != "Use" or not key["constant"]
                or key["type"] != "usize" or key["place"] != dict(local=local, projection=[])
                or b.site(k)["span"] != list(op[10:12]) or b.source(k) != str(n)
                or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == op[10:12])):
            return
        expr = op[:2]
        item += f"[{n}]"
        if b.d.source[slice(*expr)].decode() != item:
            return
        ty = size[1]
        path.append(k)
    s = tuple(b.site(j)["span"])
    prefix = "&mut " if mutable else "&"
    if (b.v[0]["ty"] != prefix + ty or b.source(j) != prefix + item or s[1] != expr[1]
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == s)
            or any(b.rows[i]["lane"] != "normal" or b.site(i)["macros"] for i in path)):
        return
    steps = chain(b, j, mutable=mutable, raw=mutable)
    if not steps or not (root := allocation(b, j)) or root[0] != addr:
        return
    proof = projected(b, j, *root)
    if (proof and proof[:2] == (item, ty) and set(path[1:]) <= set(proof[2])):
        return item, mutable, steps, [addr, *proof[2]]


def reaches_output(b, m, path):
    return (m.hit and not m.lane and m.line == m.end and not b.d.stroke_lanes.get(m.id, "")
            and all(on_site(b, i, m) and check_path(b, i, m, "") and not outcomes(b, b.events[i]["at"][0])
                    for i in path))


CUT = "Tracking through the temporary ends before return."


def cuts(b, steps):
    """A storage kill on each scratch slot, despite the lifetime reaching Return.

    The last kill is immediately before Return. Never interpret it as an
    end of the reference delivered to the caller, or as an NLL region exit.
    """
    w = b.events[steps[-1]]
    k, stop = b.blocks[w["at"][0]]["end"]
    if w["place"] != dict(local=0, projection=[]) or w["at"] != [k, stop - 2]:
        return
    result = []
    for i in steps[::2]:
        issue = b.events[i]
        if issue["loan"] is None:
            continue
        l = issue["place"]["local"]
        n = only(j for j in b.kind["LoanEnd"] if b.events[j]["loan"] == issue["loan"])
        if n is None or not b.scratch(l) or b.rows[n]["lane"] != "normal":
            return
        e = b.events[n]
        site = b.site(n)
        r, at = e["at"]
        if (not same_loan(b, issue) or e["imaginary"] or e["place"] != issue["place"]
                or r != k or issue["at"][0] != k or not issue["at"][1] < at < stop
                or e["successor"] != [k, at + 1] or edges(b, e["at"]) != [(k, at + 1)]
                or site.get("ends_slot") != l or site["span"] != site["callsite"]
                or site["macros"] or site["lowering"]
                or any(j == issue["loan"] for _, j in b.raw["region_exits"])
                or not includes(b, i, n) or not any(q == e for q in b.raw["events"])):
            return
        if i == steps[-2]:
            end = b.sites[loc((k, stop))]["span"]
            if (e["successor"] != [k, stop] or end != [site["span"][1]] * 2 or b.source(n) != "}"
                    or (k, stop) not in region_points(b.raw["indexed"].get(str(issue["region"]), ""))):
                return
        result.append(n)
    if result and result == sorted(result, key=lambda n: b.events[n]["at"]):
        return result


def static_text(b, item, mutable, path, *, plain=False):
    how = "a mutable" if mutable else "an immutable"
    full = [f"Rust takes {how} reference to {item}.", "The function returns a reborrow of that reference."]
    brief = [f"Take {how} reference to {item}, then return a reborrow."]
    if plain:
        full = [f"This returns a mutable reference to {item}.",
                "Before return, Rust stops tracking this reborrow through the temporary.",
                "The returned reference stays valid."]
        brief = [f"The function returns a mutable reference to {item}.", CUT, "The reference stays valid."]
    elif mutable:
        full.append(CUT)
        brief.append(CUT)
    row = b.site(path[-1])["line"]
    glyph = only(t for t in b.lines[row] if t.m.symbols == ("↩", ""))
    if glyph:
        t, m = glyph, glyph.m
        if (m.role == "fn" and not m.binding and not m.column and m.handle is None
                and only(h[4] for h in b.d.hir["body"] if h[2] <= m.line <= h[3]) == b.owner
                and m.symbols == ("↩", "") and m.endpoints == (None, None)
                and reaches_output(b, m, path)
                and t.words == [[("", phrase) for phrase in words] for words in (full, brief)]):
            yield t.target, [0, 1 if plain else 2], [0, 1]


def plain_static(b, n):
    """The direct static caption states only the original mutable borrow."""
    q = b.events[n]
    if (q["kind"] != "Mut { kind: Default }" or q["place"]["projection"] != ["deref"] or q["fields"]
            or not (root := allocation(b, n)) or not root[1]["static_item"]["mutable"]):
        return
    view = projected(b, n, *root)
    if not view:
        return
    name, ty, extra = view
    if extra or b.source(n) != "&mut " + name or b.v[0]["ty"] != "&mut " + ty:
        return
    steps = chain(b, n, mutable=True, raw=True)
    if steps and (ends := cuts(b, steps)):
        cite = only(static_text(b, name, True, [root[0], *steps], plain=True))
        if cite:
            return cite, [root[0], *steps[1:], *ends]


def last_use(b, q, l, j):
    """Direct use of the caller's reference, then a single checked IndexMut."""
    c = call(b, q.result)
    e = b.events[q.loan]
    r = b.events[q.result]
    p = dict(local=l, projection=[])
    v = b.v[l]
    use = only(b.peers(e["at"], "ReferenceLastUse", p))
    bound = only(b.peers(e["at"], "CallerBoundary", p))
    if (use is None or bound is None or b.events[use]["also_defines"] or b.events[bound]["imaginary"]
            or b.events[bound]["successor"] != r["at"] or b.site(use) != b.site(q.loan)
            or not v["ref"] or v["immutable_ref"] or v["copy_type"] or b.defs[l] or b.users[l] != [q.loan]
            or not c or c.args != {1: q.moved} or c.block["callee"] != "std::ops::IndexMut::index_mut"
            or c.block["arguments"][0] != b.site(q.loan) or c.block["arguments"][1]["span"] != list(q.op[10:12])
            or not only(h for h in b.d.hir["literal"] if h[4] == b.owner and h[:2] == q.op[10:12])
            or not actual(b, q.stage) or not actual(b, q.result)
            or b.events[q.moved]["repr"] != b.events[q.stage]["repr"]
            or e["loan"] is None or any(idx == e["loan"] for _, idx in b.raw["region_exits"])
            or not c.block["checked"] or c.block["checked_targets"] != c.block["targets"]
            or edges(b, r["at"]) != [tuple(r["successor"])] or not b.reaches(q.stage, q.moved)
            or b.events[j]["at"][0] != r["successor"][0] or not b.reaches(q.result, j)):
        return
    live = set(region_points(b.raw["indexed"].get(str(e["region"]), "")))
    k, x = e["at"]
    t, y = b.events[j]["at"]
    if (k == r["at"][0] and all((k, u) in live for u in range(x, r["at"][1] + 1))
            and all((t, u) in live for u in range(y + 1))):
        return use, bound


def field(b, q):
    origin = receiver(b, q)
    j = sole(b, q.result, {"Borrow"})
    if not q.mutable or not origin or j is None:
        return
    item, root, label, via = origin
    r = b.events[j]
    parts = r["place"]["projection"]
    result = b.events[q.result]
    if (root is None or not b.v[root]["arg"] or not b.v[root]["ty"].startswith("&mut std::vec::Vec<")
            or b.events[q.loan]["place"] != dict(local=root, projection=["deref"])
            or label != b.root(root) or item != q.text or len(r["fields"]) != 1
            or len(parts) != 2 or parts[0] != "deref" or not isinstance(parts[1], dict)
            or set(parts[1]) != {"field"} or r["place"]["local"] != result["place"]["local"]
            or not b.reaches(q.result, j) or result["successor"] != [r["at"][0], 0]):
        return
    prior = last_use(b, q, root, j)
    if not prior:
        return
    value = erased(result["type"]).removeprefix("&mut ")
    name, = r["fields"]
    # The HIR field token and MIR field number must agree. Consult
    # a struct literal with the same resolved type even in another body.
    shapes = {tuple(e["aggregate"]["fields"]) for d in b.d.bodies.values() for e in d["events"]
              if e.get("aggregate") and e["aggregate"]["kind"] == "struct" and erased(e["type"]) == value}
    shape = only(shapes)
    n = parts[1]["field"]
    op = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[6:8] == q.op[:2])
    a, z = b.site(j)["span"]
    if (not shape or len(set(shape)) != len(shape) or not 0 <= n < len(shape) or shape[n] != name or not op or op[-1] != name
            or op[:2] != (q.op[0], z) or b.source(j) != "&mut " + item + "." + name
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (a, z))):
        return
    steps = chain(b, j, mutable=True)
    if (not steps or any(b.events[i]["region"] == b.events[q.loan]["region"] for i in steps[::2])
            or any(b.rows[k]["lane"] != "normal" for k in via)
            or any(b.site(i) != b.site(j) for i in steps)):
        return
    return item, root, label, name, steps, [*via, *prior]


BOTH = "Tracking through the indexing result and the final temporary ends before return."


def field_text(b, item, root, label, name, path, *, dual=None):
    if dual is None:
        yield from field_text(b, item, root, label, name, path, dual=False)
        yield from field_text(b, item, root, label, name, path, dual=True)
        return
    full = [f"Rust borrows *{label} mutably for {item}.",
            f"This is the last direct use of the caller’s reference in {label}.",
            f"Using the reference from indexing, Rust takes a mutable reference to {item}.{name} and returns a reborrow.",
            CUT]
    brief = [f"Mutable borrow of *{label} for {item}.", f"Last direct use of parameter {label}.",
             f"Take a mutable reference to {item}.{name} through the indexing result, then return a reborrow.", CUT]
    if dual:
        # The base of the field Ref, the scratch copy of this reference
        # and the operand reborrowed into _0 are three different slots.
        steps = path[-6:]
        if (len(steps) != 6 or any(b.events[j]["k"] != "Borrow" for j in steps[::2])
                or chain(b, steps[0], mutable=True) != steps or not (ends := cuts(b, steps))
                or len(ends) != 3 or not distinct(b, steps, ends)):
            return
        full[2:] = [f"Rust borrows {item}.{name} mutably through the indexing result and returns a reborrow.", BOTH]
        brief[2:] = [f"Mutable reference to {item}.{name} through the indexing result, then a returned reborrow.", BOTH]
    for t in b.participants[root]:
        m = t.m
        if (not reaches_output(b, m, path) or not anchored(b, m) or not binding(b, m.binding, root)
                or column(b, root, m) != label or not dot(b, path[-1], m)
                or t.words != [[("", phrase) for phrase in words] for words in (full, brief)]):
            continue
        glyph = only(k for k in b.participants[root] if k.m.role == "call" and k.m.words == m.words
                     and k.m.line == m.line and k.m.handle == m.handle and k.m.binding == m.binding
                     and k.m.symbols == m.symbols and k.m.endpoints == m.endpoints
                     and reaches_output(b, k.m, path) and column(b, root, k.m) == label)
        if (not glyph or not combined(b, (t.target, [0, 1], [0, 1]))
                or not joined_parts(b, m, glyph.m, full, brief)):
            continue
        yield [glyph.match(quote(full[0]), quote(brief[0])), t.match(quote(full[2]), quote(brief[2]))]


def distinct(b, steps, ends):
    issues = steps[::2]
    slots = [b.events[j]["place"]["local"] for j in issues]
    places = [b.events[j]["store"]["local"] for j in issues]
    cut = [b.events[n]["at"] for n in ends]
    return (len(set(slots)) == len({b.events[j]["loan"] for j in issues}) == 3
            and places == slots[1:] + [0] and all(b.scratch(x) for x in slots)
            and b.events[issues[1]]["at"] < cut[0] < cut[1] < b.events[issues[2]]["at"] < cut[2]
            and all(tracked(b, j, n) for j, n in zip(issues, ends, strict=True)))


def joined_parts(b, point, callmark, full, brief):
    """The call lends the receiver. Only the dot supplies the field clause."""
    for m, part in ((point, slice(1, None)), (callmark, slice(0, 1))):
        node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == m.id)
        if node is None:
            return False
        for attr, words in (("text", full), ("brief", brief)):
            if unescape(node.get("data-tooltip-" + attr, "")) != " ".join(words[part]):
                return False
    return True


def run(b):
    for j in b.kind["Borrow"]:
        if not (found := static(b, j)):
            if not b.rows[j]["rule"] and not b.reasons[j] and (plain := plain_static(b, j)):
                cite, support = plain
                b.record([j], [cite], "static reference returned through a temporary with a storage cut",
                         via=support, unbound="fn")
            continue
        item, mutable, steps, via = found
        ends = cuts(b, steps) if mutable else []
        if ends is None:
            continue
        if hit := only(static_text(b, item, mutable, via + steps)):
            events = [i for i in steps[:2] + steps[-2:] if not b.reasons[i] and not b.rows[i]["rule"]]
            if events:
                b.record(events, [hit], "indexed static borrow and its returned reborrow", unbound="fn",
                         via=[i for i in via + steps + ends if i not in events])
    for i in b.kind["CallResult"]:
        if not (q := subscript(b, i)) or not (found := field(b, q)):
            continue
        item, root, label, name, steps, via = found
        if (ends := cuts(b, steps)) and (hits := only(field_text(b, item, root, label, name, via + steps))):
            record(b, [i, *steps[:2], *steps[-2:]], hits, "indexed field borrow and its returned reborrow",
                   via + steps + ends)
            # Cite the dot's terminal clause. The singular form only
            # states the last cut. Neither form states the middle one.
            if (len(steps) == 6 and len(ends) == 3 and not b.rows[ends[0]]["rule"]
                    and not b.reasons[ends[0]] and via.count(i) == 1 and distinct(b, steps, ends)
                    and only(field_text(b, item, root, label, name, via + steps, dual=True)) == hits):
                point = hits[1][0]
                b.record([ends[0]], [hits[0], (point, [2, 2], [2, 2])],
                         "tracking through the indexing result ends before return",
                         via=[*via, *steps, *ends[1:]])
