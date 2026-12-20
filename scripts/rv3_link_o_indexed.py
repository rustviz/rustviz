"""Borrows of checked array and slice elements, including tuple fields.

The captions can say only 'the indexed element'. Prove a unique
projected access on the specified row even when two MIR index locals
have different numbers. Recover the same operation from its HIR base,
subscript and surrounding fields and the successful bounds assertion.
"""
import re

from rv3_arguments import sole
from rv3_borrows import formatting_macro, issued, issue_store, loan_key, macro_call
from rv3_boundaries import edges
from rv3_calls import call
from rv3_contact import column, field_at, indefinite, on_site, qualifier, ref_kind
from rv3_inventory import region_points
from rv3_lending import end_phrases
from rv3_link_builtin import array, shared
from rv3_link_call_ends import continuous, formatting_input
from rv3_link_issuance import unique_path
from rv3_link_o_boxonly import contrary
from rv3_link_o_projections import binding, creation
from rv3_link_payloads import agreement
from rv3_observe import LEND, READS, only, quote
from rv3_paths import joint, outcomes, written_row
from rv3_transfers import tuple_fields


def operand(b, n, ordinal, op):
    return only(j for j in b.peers(b.events[n]["at"], READS)
                if b.events[j]["ordinal"] == ordinal and b.events[j]["op"] == op
                and b.events[j]["copy_type"])


def bounds(b, i, idx, op, size):
    """The Ref is the first instruction on the success edge of Assert."""
    q = b.events[i]
    h = only(b.defs[idx])
    if h is None or not b.scratch(idx) or b.v[idx]["ty"] != "usize" or not b.reaches(h, i):
        return
    init = b.events[h]
    block = b.blocks[init["at"][0]]
    n = init.get("usize")
    if (init["k"] != "Assignment" or init["op"] != "Use" or init["type"] != "usize"
            or init["place"] != dict(local=idx, projection=[]) or not init["constant"]
            or n is None or n < 0 or size is not None and n >= size
            or tuple(b.site(h)["span"]) != op[10:12] or b.site(h)["macros"]
            or not block["real"] or block["cleanup"] or not block["checked"]
            or block["targets"] != block["checked_targets"]
            or edges(b, block["end"]) != [tuple(q["at"])] or q["at"][1]
            or b.pred[tuple(q["at"])] != {tuple(block["end"])}):
        return
    test = only(j for j in b.peers(block["end"], "Move") if b.events[j]["op"] == "Assert"
                and b.events[j]["ordinal"] == 0 and b.events[j]["type"] == "bool")
    if test is None or (limit := b.definition(test)) is None:
        return
    lt = b.events[limit]
    if (lt.get("operator") != "Lt" or lt["type"] != "bool" or lt["op"] != "Operator"
            or lt.get("usize") != size or lt["at"][0] != init["at"][0]):
        return
    args = [operand(b, limit, 0, "Operator"), operand(b, test, 2, "Assert")]
    if any(j is None or b.definition(j) != h or b.events[j]["type"] != "usize" for j in args):
        return
    if size is None:
        # For a slice the same metadata value supplies both lengths.
        reads = [operand(b, limit, 1, "Operator"), operand(b, test, 1, "Assert")]
        if any(j is None for j in reads):
            return
        meta = b.definition(reads[0])
        if (meta is None or b.definition(reads[1]) != meta or b.events[meta]["type"] != "usize"
                or b.events[meta]["operator"] != "PtrMetadata"):
            return
        x = operand(b, meta, 0, "Operator")
        root = q["place"]["local"]
        if (x is None or b.events[x]["place"] != dict(local=root, projection=[])
                or not b.v[root]["immutable_ref"]):
            return
        args += [*reads, meta, x]
    via = [limit, test, *args]
    if all(tuple(b.site(j)["span"]) == op[:2] and not b.site(j)["macros"] for j in via):
        return [h, *via]


def member(b, span, field, ty, stop):
    pair = tuple_fields(ty)
    if not pair or field not in (0, 1):
        return
    f = only(t for t in b.d.hir["field"] if t[4] == b.owner and t[6:8] == span
             and t[0] == span[0] and span[1] < t[1] <= stop and t[-1] == field)
    if f:
        return f[:2], pair[field]


def element(b, i):
    q = b.events[i]
    p = q["place"]
    l, steps = p["local"], p["projection"]
    v = b.v[l]
    site = b.site(i)
    a, z = site["span"]
    op = only(u for u in b.d.hir["operation"] if u[4] == b.owner and u[-1] == "index"
              and a <= u[0] < u[1] <= z)
    use = only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z)
    if (not op or not use or not op[0] == op[6] == use[0] or use[-1] != b.root(l)
            or not use[1] <= op[7] < op[10] < op[11] < op[1]
            or v["ref"] != v["ty"].startswith("&") or v["immutable_ref"] and not v["ref"]):
        return
    span, ty = use[:2], v["ty"]
    root, tail, behind, indirect = None, None, False, False
    if steps[0] == "deref":
        indirect = True
        steps = steps[1:]
        if v["ref"] and v["immutable_ref"] and ty.startswith("&["):
            ty = ty[1:]
        elif not v["ref"] and ty.startswith("std::boxed::Box<[") and ty.endswith("]>"):
            ty = ty[len("std::boxed::Box<"):-1]
        else:
            return
    elif "field" in steps[0]:
        root = steps[0]["field"]
        first = member(b, span, root, ty, z)
        if not first:
            return
        span, ty = first
        steps = steps[1:]
    if (span != op[6:8] or not steps or "index" not in steps[0] or len(steps) > 2
            or not ty.startswith("[") or not ty.endswith("]")):
        return
    array = re.fullmatch(r"\[(.+); (\d+)\]", ty)
    if array:
        ty, size = array[1], int(array[2])
    elif indirect and v["immutable_ref"]:
        ty, size = ty[1:-1], None
    else:
        return
    checked = bounds(b, i, steps[0]["index"], op, size)
    if not checked:
        return
    span = op[:2]
    shared = q["kind"] == "Shared"
    if steps[1:] == ["deref"]:
        behind = True
        if ty.startswith("&mut "):
            if q["loan"] is None:
                return
            ty = ty[5:]
        elif ty.startswith("&") and shared:
            ty = ty[1:]
        else:
            return
    elif len(steps) == 2:
        tail = steps[1].get("field") if isinstance(steps[1], dict) else None
        last = member(b, span, tail, ty, z)
        if not last or indirect:
            return
        span, ty = last
    addr = only(u for u in b.d.hir["address"] if u[4] == b.owner and u[:2] == (a, z))
    if (span[1] != z or (span[0] != a) != bool(addr)
            or q["fields"] != [str(k) for k in (root, tail) if k is not None]
            or b.v[q["store"]["local"]]["ty"] != ("&" if shared else "&mut ") + ty):
        return
    return checked, (use, root, indirect, behind, tail)


def denotation(b, i, m, shape):
    use, root, indirect, behind, tail = shape
    pos = 0 if m.role == "arrow" else None
    l = b.events[i]["place"]["local"]
    base = column(b, l, m, pos, field=True)
    key = b.binding(m, m.endpoints[0])
    if (not base or not binding(b, key, l) or use[5:7] != (key.start, key.stop)
            or base.startswith("*") or not m.symbols[0]
            or re.sub(r"@[^.]+", "", m.symbols[0]) != base):
        return
    if root is not None:
        if field_at(b.d.members[key], (root,)) != str(root) or base.partition(".")[2] != str(root):
            return
    elif "." in base:
        return
    if tail is not None:
        return base + "[…]." + str(tail)
    return ("the value behind " if behind else "") + "the indexed element of " + ("*" if indirect else "") + base


def origin(b, i):
    q = b.events[i]
    pt = q["at"]
    l, k = q["place"]["local"], q["store"]["local"]
    bb = b.blocks[pt[0]]
    if (not b.root(l) or b.v[l]["guard_ref"] or not bb["real"] or bb["cleanup"]
            or q["store"]["projection"] or not k or only(b.peers(pt, LEND)) != i
            or not (b.v[k]["user"] or b.scratch(k)) or b.v[k]["guard_ref"] or contrary(b, i)):
        return
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or b.events[a]["successor"] is not None
            or b.site(i) != b.site(a)
            or only(j for j in b.defs[k] if b.events[j]["place"] == q["store"]) != a):
        return
    if q["loan"] is None:
        if (q["kind"] != "Shared" or "deref" not in q["place"]["projection"]
                or any(y["at"] == pt for y in b.raw["loans"])):
            return
        regions = b.raw["inferred"]
    else:
        if "activate" in b.raw["loans"][q["loan"]]:
            return
        regions = b.raw["indexed"]
    if tuple(pt) not in region_points(regions.get(str(q["region"]), "")):
        return
    form = element(b, i)
    if not form:
        return
    checked, shape = form
    # A shared call through a reference in an array already has a
    # paired reading. Do not let one surviving clause rescue a broken
    # start/end pair, including split dot and call glyphs.
    if (len(q["place"]["projection"]) == 2 and q["place"]["projection"][1] == "deref"
            and (item := array(b, i)) and shared(b, i, item)):
        return
    site = b.site(i)
    if site["macros"]:
        mac = formatting_macro(b, i)
        if not mac or not b.events[a]["auto_ref"] or not b.scratch(k):
            return
        pack = only((c.result, steps) for j in b.kind["CallResult"] if macro_call(b, j) == mac
                    and (c := call(b, j)) and (steps := formatting_input(b, i, a, c)))
        if not pack:
            return
        checked += [pack[0], *pack[1][1]]
    elif site["span"] != site["callsite"] or site["lowering"]:
        return
    return a, checked, shape


def path(steps):
    """The subscript temporary number is invisible in the caption."""
    return ["index" if "index" in s else s for s in steps]


def single(b, n):
    e = b.events[n]
    p = e["place"]
    group = b.users[p["local"]] if e["k"] == "Borrow" else b.kind["LoanEnd"]
    for j in group:
        r = b.events[j]
        if (j == n or r["k"] not in (LEND if e["k"] == "Borrow" else {"LoanEnd"})
                or r["place"]["local"] != p["local"]
                or path(r["place"]["projection"]) != path(p["projection"])):
            continue
        if written_row(b, n) == written_row(b, j) and b.rows[j]["lane"] == "normal":
            return False
    return True


def capitalized(name):
    return "[Tt]" + quote(name[1:]) if name.startswith("the ") else quote(name)


def read(b, n, t, full, short):
    hit = t.match(full, short, context=qualifier(b, n))
    cue = agreement(t, hit)
    if cue in (None, "On this path, "):
        return
    e = b.events[n]
    if cue.startswith("When "):
        terms = cue[5:-2].split(" and ")
        cases = outcomes(b, e["at"][0])
        if len(terms) != len(cases) or not joint(b, cases, terms):
            return
    if e["k"] == "Borrow":
        if not unique_path(b, n, t.m, cue):
            return
    elif not cue:
        # If a borrow ends on several edges, require this edge in
        # words. Do not infer a missing prefix from a nearby end.
        if any(j != n and loan_key(b.events[j]) == loan_key(e)
               and b.rows[j]["lane"] == "normal" and not b.rows[j]["rule"] for j in b.kind["LoanEnd"]):
            return
        x, y = b.site(n)["callsite"]
        if any(w == b.owner and leg[:2] != leg[4:6] and leg[0] <= x < y <= leg[1]
               and leg_id not in t.m.lane.split("/")
               for (w, leg_id), leg in b.d.legs.items()):
            return
    return hit


def dot(b, n, m):
    return (m.role == "dot" and m.binding and m.endpoints == (m.handle, None)
            and m.line == m.end and on_site(b, n, m)
            and (not m.lane or b.d.stroke_lanes.get(m.id) == m.lane))


def start(b, i, a, shape):
    q = b.events[i]
    k = q["store"]["local"]
    l = q["place"]["local"]
    kind = ref_kind(b.v[k])
    mac = formatting_macro(b, i)
    if b.v[k]["user"]:
        if not creation(b, i):
            return
        for t in b.overlays[0, l]:
            m = t.m
            if (m.role != "arrow" or m.line != m.end or not on_site(b, i, m)
                    or not (name := denotation(b, i, m, shape)) or not (dst := column(b, k, m, 1))):
                continue
            key = b.binding(m, m.endpoints[1])
            noun = indefinite(b.v[k])
            if (not binding(b, key, k) or m.symbols[1].partition("@")[0] != dst
                    or b.v[k]["source"]["span"] != [key.start, key.stop]):
                continue
            full = quote(dst + " receives " + noun + " to " + name + ".")
            short = capitalized(name) + quote(" borrowed for " + dst + " (" + kind + ").")
            hit = read(b, i, t, full, short)
            if not hit:
                continue
            for u in b.participants[k]:
                if (not dot(b, a, u.m) or u.m.binding != key or u.m.handle != m.endpoints[1]
                        or column(b, k, u.m) != dst):
                    continue
                held = u.match(quote(dst + " now holds " + noun + "."), quote(dst + " gets " + noun + "."),
                               context=qualifier(b, a))
                if agreement(u, held) == agreement(t, hit):
                    yield [hit, held], "indexed reference delivered to binding", []
        return
    for t in b.participants[l]:
        m = t.m
        if not dot(b, i, m) or not (name := denotation(b, i, m, shape)):
            continue
        if mac:
            stem = quote(mac[1] + "! borrows " + name + " immutably")
            hit = read(b, i, t, stem + r" for formatting\.", stem + r"\.")
            if hit:
                yield [hit], "checked indexed formatting input", []
            continue
        full = "[Tt]he " + quote(kind + " borrow of " + name + " starts here.")
        short = capitalized(name) + quote(" borrowed (" + kind + ").")
        hit = read(b, i, t, full, short)
        if hit:
            yield [hit], "borrow starts on checked index projection", []
            continue
        arg = sole(b, a, {"Move"})
        c = call(b, arg) if arg is not None else None
        if (not c or c.args.get(1) != arg or b.events[arg]["op"] != "Call"
                or b.definition(arg) != a or not b.events[a]["auto_ref"]
                or not b.events[arg]["move_out"] or not on_site(b, arg, m)):
            continue
        for fn in c.names():
            adverb = "immutably" if kind == "immutable" else "mutably"
            full = quote(fn + " borrows " + name + " " + adverb + ".")
            noun = "[Ii]mmutable" if kind == "immutable" else "[Mm]utable"
            short = noun + quote(" borrow of " + name + " for " + fn + ".")
            hit = read(b, i, t, full, short)
            if hit:
                yield [hit], "call borrows checked indexed place", [arg, c.result]


def finish(b, i, n, shape):
    q, e = b.events[i], b.events[n]
    l, k = q["place"]["local"], q["store"]["local"]
    if (edges(b, e["at"]) != [tuple(e["successor"])] or not continuous(b, i, n)
            or not single(b, n) or contrary(b, n)):
        return
    c = call(b, n)
    if formatting_macro(b, i) and (not c or macro_call(b, n) != macro_call(b, i)
                                   or not formatting_input(b, i, issue_store(b, i), c)):
        return
    kind = ref_kind(b.v[k])
    suffixes = {""}
    if b.v[k]["user"]:
        if not creation(b, i):
            return
        suffixes = {" created for " + label for u in b.participants[k] if dot(b, i, u.m)
                    and binding(b, u.m.binding, k) and (label := column(b, k, u.m))}
    for t in b.participants[l]:
        if not dot(b, n, t.m) or not (name := denotation(b, i, t.m, shape)):
            continue
        for suffix in suffixes:
            stem = "[Tt]he " + quote(kind + " borrow of " + name + suffix + " ends")
            for full, short in end_phrases(b, n):
                hit = read(b, n, t, stem + quote(" " + full + "."), stem + quote(short + "."))
                if hit:
                    yield hit, [c.result] if c else []


def run(b):
    ends = {}
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if not b.rows[n]["rule"] and not b.reasons[n] and any("index" in x for x in e["place"]["projection"]):
            ends.setdefault(loan_key(e), []).append(n)
    for i in b.kind["Borrow"]:
        q = b.events[i]
        if b.rows[i]["rule"] or not any("index" in x for x in q["place"]["projection"]):
            continue
        if b.reasons[i] and not ends.get(loan_key(q)):
            continue
        proof = origin(b, i)
        if not proof:
            continue
        a, checked, shape = proof
        if not b.reasons[i] and single(b, i) and (seen := only(start(b, i, a, shape))):
            hits, reason, extra = seen
            b.record([i], hits, reason, via=[a, *checked, *extra])
        for n in ends.get(loan_key(q), ()):
            result = only(finish(b, i, n, shape))
            if result:
                hit, extra = result
                b.record([n], [hit], "continuous indexed borrow ends", via=[i, a, *checked, *extra])
