"""A borrow of a specific field, selected payload or indexed element.

Both endpoints matter. A binding in a pattern names the recipient,
whereas an ordinary initializer has a resolved *use* of the lender.
In either case match the projected place on the arrow and the typed
receipt on the exact binding dot. No inference of a loan end.
"""
import re

from rv3_borrows import issued, issue_store
from rv3_contact import access_name, anchors, column, field_at, indefinite, on_site, qualifier, ref_kind
from rv3_inventory import region_points
from rv3_link_branch_ends import decision
from rv3_link_guards import origin as guard_origin
from rv3_link_issuance import unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement, source_pattern
from rv3_link_variants import details, unchanged
from rv3_observe import LEND, READS, only, quote
from rv3_paths import outcomes, written_row
from rv3_products import field_of
from rv3_transfers import payload


def binding(b, key, l, *, guard=False):
    if not key or key.local != l or key.body != b.body or key.name != b.root(l):
        return
    pos = key.start, key.stop
    if ((not guard and b.d.by_definition.get((b.body, *pos)) != key)
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == pos and h[-1] == key.name)):
        return
    return only(h for h in b.d.hir["binding"] if h[:2] == pos and h[4] == key.name)


def view(b, a, key):
    """A guard may share this HIR definition with a second MIR local."""
    other = b.d.by_definition.get((b.body, key.start, key.stop))
    if other == key:
        return []
    if (not other or other.body != b.body or other.name != key.name
            or (other.start, other.stop) != (key.start, key.stop) or not b.v[other.local]["guard_ref"]):
        return
    slot = dict(local=other.local, projection=[])
    n = only(j for j in b.kind["GuardView"] if b.events[j]["place"] == slot)
    pair = guard_origin(b, n) if n is not None else None
    if not pair:
        return
    loan, store, g, _, _, _, _ = pair
    e = b.events[loan]
    if (e["place"] == b.events[a]["place"] and e["store"] == slot and b.reaches(a, loan)
            and b.site(loan) == b.site(a) and tuple(b.v[key.local]["pattern"]["span"]) == g[7:9]):
        return [loan, store, n]


def creation(b, i):
    q = b.events[i]
    p, dst = q["place"], q["store"]
    l, k = p["local"], dst["local"]
    v, w = b.v[l], b.v[k]
    pat, site = w.get("pattern"), b.site(i)
    bb = b.blocks[q["at"][0]]
    if (not p["projection"] or p["projection"] == ["deref"] or dst["projection"] or l == k
            or not b.root(l) or not b.root(k) or v["guard_ref"] or w["guard_ref"] or not w["user"]
            or not bb["real"] or bb["cleanup"] or not pat or pat["macros"] or pat["span"] != pat["callsite"]
            or site["macros"] or site["span"] != site["callsite"]):
        return
    debug = only(h for h in w.get("names", ()) if h["place"] == dst)
    if not debug or debug["source"] != w["source"] or contrary(b, i):
        return
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or only(b.peers(q["at"], LEND)) != i
            or b.events[a]["successor"] is not None or b.site(a) != site
            or only(j for j in b.defs[k] if b.events[j]["place"] == dst
                    and written_row(b, j) == written_row(b, i)) != a):
        return
    if q["loan"] is None:
        if (q["kind"] != "Shared" or p["projection"][0] != "deref" or not v["immutable_ref"]
                or any(h["at"] == q["at"] for h in b.raw["loans"])):
            return
        regions = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][q["loan"]]:
            return
        regions = b.raw["indexed"]
    if tuple(q["at"]) not in region_points(regions.get(str(q["region"]), "")):
        return
    x, y = site["span"]
    start, stop = pat["span"]
    written = only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == (x, y))
    if written:
        decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == (x, y)
                    and h[10:12] == (start, stop) and h[6] <= start < stop < x < y <= h[7])
        use = only(h for h in b.d.hir["use"] if h[4] == b.owner and x < h[0] < h[1] <= y)
        if decl and use:
            return a, l, k, use, True
    elif start <= x < y <= stop and w["source"]["span"] == [x, y]:
        return a, l, k, None, False


def selected(b, i, key, label, indirect, ty):
    """The discriminant and the borrowed field concern the same value."""
    q = b.events[i]
    pick = payload(b, i)
    if not pick:
        return
    case, pos, variant, field, tail = pick
    test = decision(b, *case[2:4])
    if (pos != int(indirect) or tail or not test or test[0] != case
            or not unchanged(b, case[4], i)):
        return
    tag, arity = case[1], variant["arity"]
    if indirect:
        # HIR's list of owned variants stops at a reference. Only the
        # numeric field path and variant table are available through it.
        member = field
        label = "*" + label
    else:
        data = details(b, i, key)
        if not data or data[0] or data[2:] != (tag, arity, [], test[1]):
            return
        member = data[1]
    if q["fields"] != [str(member)]:
        return
    v = b.v[key.local]
    root = v["ty"]
    if indirect:
        prefix = "&" if v["immutable_ref"] else "&mut "
        if not root.startswith(prefix) or v["immutable_ref"] and root.startswith("&mut "):
            return
        root = root[len(prefix):]
    if root.startswith("std::option::Option<"):
        if tag != "Some" or field or arity != 1 or root != "std::option::Option<" + ty + ">":
            return
        text = "the String in " if ty == "std::string::String" else "the Some part of "
    elif isinstance(member, str):
        return
    elif arity > 1:
        text = field_of(tag + "(…) in ", str(member))
    else:
        text = "the " + tag + " part of "
    return text + label, test[1]


def measured(b, i, minimum):
    """Follow the length test from the branch to this exact slice."""
    q = b.events[i]
    pat = b.v[q["store"]["local"]]["pattern"]["span"]
    test = only(r for case in outcomes(b, q["at"][0]) if case[:2] == ("bool", True)
                and (r := decision(b, *case[2:4])) and r[0] == case and b.site(r[1][1])["span"] == pat)
    if not test:
        return
    cond, j = test[1]
    op = b.events[j]
    if op.get("operator") not in ("Ge", "Eq") or b.site(j)["macros"]:
        return
    via = [cond, j]

    def origin(n, ordinal):
        read = only(u for u in b.peers(b.events[n]["at"], READS) if b.events[u]["ordinal"] == ordinal)
        if read is None:
            return
        write = b.definition(read)
        if write is None or b.site(write)["span"] != pat:
            return
        via.extend((read, write))
        return write

    limit = origin(j, 1)
    if (limit is None or not b.events[limit]["constant"] or b.events[limit]["op"] != "Use"
            or b.events[limit]["usize"] != minimum):
        return
    meta = origin(j, 0)
    if meta is not None and b.events[meta]["op"] == "Use":
        meta = origin(meta, 0)
    if meta is None or b.events[meta]["operator"] != "PtrMetadata":
        return
    l = q["place"]["local"]
    if b.v[l]["immutable_ref"]:
        j = only(b.peers(b.events[meta]["at"], READS))
        if (j is not None and b.events[j]["k"] == "Copy" and b.events[j]["copy_type"]
                and b.events[j]["place"] == dict(local=l, projection=[]) and unchanged(b, meta, i)):
            return via + [j]
        return
    ptr = origin(meta, 0)
    place = dict(local=l, projection=["deref"])
    if (ptr is not None and b.events[ptr]["op"] == "RawPtr" and b.events[ptr]["input"] == place
            and unchanged(b, ptr, i)):
        return via


def subplace(b, i, m, key, use, written):
    """Return a typed denotation and the operations proving any variant."""
    q = b.events[i]
    p, dst = q["place"], q["store"]
    steps = p["projection"]
    l = p["local"]
    v, w = b.v[l], b.v[dst["local"]]
    base = column(b, l, m, 0, field=True)
    if not base:
        return
    indirect = steps[0] == "deref"
    if indirect:
        if not v["ref"] or not w["immutable_ref"] and v["immutable_ref"]:
            return
        steps = steps[1:]
    if not steps or any(not isinstance(s, dict) for s in steps):
        return
    if indirect != v["ref"] or v["ref"] != v["ty"].startswith("&"):
        return
    need = not indirect and not w["immutable_ref"]
    if need and not only(h for h in b.d.hir["editable"] if h[:2] == use[5:7] and h[-1]):
        return
    label = base.partition(".")[0]
    prefix = "&" if w["immutable_ref"] else "&mut "
    if not w["ty"].startswith(prefix) or w["immutable_ref"] and w["ty"].startswith("&mut "):
        return
    ty = w["ty"][len(prefix):]
    extra = []
    if all("field" in s for s in steps):
        if indirect:
            return
        shape = "field"
        indices = tuple(s["field"] for s in steps)
        members = b.d.members[key]
        if (len(q["fields"]) != len(indices)
                or v.get("product_fields") is not None and not 0 <= indices[0] < v["product_fields"]
                or any(field_at(members, indices[:n+1]) != name for n, name in enumerate(q["fields"]))):
            return
        name = access_name(b, i, m, 0)
        if not name or name != label + "." + members[indices] or base not in (label, name):
            return
        if base != name and any(other == key and b.d.columns.get(h) == name for h, other in b.addressed.items()):
            return
        if written:
            # Walk back along HIR field expressions to the resolved use.
            stop = b.site(i)["span"][1]
            for part in reversed(q["fields"]):
                f = only(h for h in b.d.hir["field"] if h[4] == b.owner and h[1] == stop
                         and h[0] == h[6] == use[0] and str(h[-1]) == part)
                if not f:
                    return
                stop = f[7]
            if stop != use[1]:
                return
    elif written or base != label:
        return
    elif len(steps) == 1 and "constant_index" in steps[0]:
        if not indirect:
            return
        prefix = "&" if v["immutable_ref"] else "&mut "
        slot = steps[0]["constant_index"]
        seq = re.fullmatch(re.escape(prefix + "[" + ty + "; ") + r"(\d+)\]", v["ty"])
        minimum, offset = slot["min_length"], slot["offset"]
        if q["fields"] or not minimum or not 0 <= offset - int(slot["from_end"]) < minimum:
            return
        if seq:
            shape = "array"
            size = int(seq[1])
            if minimum > size:
                return
            n = size - offset if slot["from_end"] else offset
            name = "(*" + label + ")[" + str(n) + "]"
        elif v["ty"] == prefix + "[" + ty + "]":
            shape = "slice"
            extra = measured(b, i, minimum)
            if not extra or slot["from_end"] and offset != 1:
                return
            name = ("the last element of *" + label if slot["from_end"]
                    else "(*" + label + ")[" + str(offset) + "]")
        else:
            return
    else:
        shape = "variant"
        item = selected(b, i, key, label, indirect, ty)
        if not item:
            return
        name, extra = item
    return name, label if need else None, extra, shape


def receive(b, i, a, l, k, use, written, *, project=subplace):
    q, w = b.events[i], b.v[k]
    others = {j for j in b.users[l] if b.events[j]["k"] in LEND and b.events[j]["store"] != q["store"]}
    for arrow in b.overlays[1, k]:
        m = arrow.m
        if m.role != "arrow" or m.end != m.line or not on_site(b, i, m):
            continue
        source, dest = (b.binding(m, h) for h in m.endpoints)
        left, right = column(b, l, m, 0, field=True), column(b, k, m, 1)
        target = binding(b, dest, k, guard=True)
        start, stop = w["pattern"]["span"]
        base, dot, field = m.symbols[0].partition(".")
        if (not left or not right or left != base.partition("@")[0] + dot + field
                or right != m.symbols[1].partition("@")[0]
                or not binding(b, source, l) or not target
                or target[5] != ("ref" if w["immutable_ref"] else "mutref")
                or not start <= dest.start < dest.stop <= stop):
            continue
        owner = view(b, a, dest)
        if owner is None:
            continue
        if not written:
            x, y = b.site(i)["span"]
            if not x <= dest.start < dest.stop == y:
                continue
            use = only(h for h in b.d.hir["use"] if h[4:7] == (b.owner, source.start, source.stop)
                       and source_pattern(b, (start, stop), h[:2]))
        if not use or use[5:7] != (source.start, source.stop) or use[-1] != source.name:
            continue
        projection = project(b, i, m, source, use, written)
        if not projection:
            continue
        name, need, extra, shape = projection
        noun = indefinite(w)
        reason = "requires mut on " + need if need else ""
        full = right + " receives " + noun + " to " + name + (" (" + reason + ")" if need else "") + "."
        short = name + " borrowed for " + right + " (" + ref_kind(w) + (", " + reason if need else "") + ")."
        take = arrow.match(quote(full), quote(short), context=qualifier(b, i))
        path = agreement(arrow, take)
        if path in (None, "On this path, ") or not unique_path(b, i, m, path, distinguished=others):
            continue
        for t, label in anchors(b, k):
            d = t.m
            if (label != right or d.binding != dest or d.handle != m.endpoints[1]
                    or d.endpoints != (d.handle, None) or d.end != d.line or not on_site(b, a, d)
                    or not unique_path(b, i, d, path, distinguished=others)):
                continue
            got = t.match(quote(right + " now holds " + noun + "."), quote(right + " gets " + noun + "."),
                          context=qualifier(b, a))
            if agreement(t, got) == path:
                target = "guarded binding" if owner else "binding"
                b.record([i], [take, got], "borrow of " + shape + " projection into " + target,
                         via=[a, *owner, *extra])
                return


def run(b):
    for i in b.kind["Borrow"]:
        if not b.rows[i]["rule"] and not b.reasons[i] and (case := creation(b, i)):
            receive(b, i, *case)
