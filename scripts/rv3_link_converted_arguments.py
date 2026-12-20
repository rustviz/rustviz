"""A written & expression supplies a converted reference to a particular call.

The cast input, its destination and the eventual call operand are
distinct conclusions. A later lifetime adjustment is a premise only.
Every conclusion requires the entire route in both styles.
"""
from dataclasses import dataclass, replace
import re

from rv3_arguments import sole
from rv3_borrows import formatting_macro, issue_store, mut_required
from rv3_calls import call, logo
from rv3_contact import column, on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_issuance import reference, subject, unique_path
from rv3_link_nested import ordinary
from rv3_link_updates import dot
from rv3_link_unsized_references import conversion as unsize
from rv3_observe import LEND, READS, only
from rv3_trait_objects import plain
from rv3_paths import written_row
from rv3_results import parameter


@dataclass
class Argument:
    call: object
    number: int
    arity: int
    address: str
    recipient: str
    cast_type: str | None
    shared: bool
    source: int
    view: str
    mode: str
    route: tuple
    steps: tuple


def source(b, n, span):
    s = b.site(n)
    return (s["span"] == s["callsite"] == span and not s["macros"] and not s["lowering"]
            and s["line"] == written_row(b, n))


def movement(b, n, op):
    """Reconstruct the unique stored operand before each Move."""
    e = b.events[n]
    if (e["k"] != "Move" or e["op"] != op or len(e["move_out"]) != 1 or e["fields"]
            or e["place"]["projection"] or b.rows[n]["lane"] != "normal"):
        return
    j = b.definition(n)
    if j is None or sole(b, j) != n:
        return
    w = b.events[j]
    v = b.v[e["place"]["local"]]
    if (w["k"] != "Assignment" or w["successor"] is not None or w["fields"]
            or w["place"] != e["place"] or w["type"] != e["type"] or w["repr"] != e["repr"]
            or w["repr"]["glue"] or w["repr"]["plain"] or w["ignored_let"]
            or w["at"][0] != e["at"][0] or w["at"][1] >= e["at"][1]
            or not v["ref"] or v["needs_drop"] or v["ty"] != plain(e["type"])
            or e["copy_type"] != v["copy_type"] or v["copy_type"] != v["immutable_ref"]
            or v["source"] != b.site(j) or not b.scratch(e["place"]["local"])
            or any(q != n and set(b.events[q]["move_out"]).intersection(e["move_out"])
                   for q in b.kind["Move"])):
        return
    return j


def borrow(b, i, shared, obj=False):
    w = b.events[i]
    j = only(b.peers(w["at"], "Borrow"))
    if (w["op"] != "Ref" or not w["auto_ref"] or w["fields"] or w["place"]["projection"]
            or w["constant"] or w["successor"] is not None or j is None
            or not b.scratch(w["place"]["local"]) or b.site(i) != b.site(j)
            or w["ignored_let"] or w["aggregate"] or w["repr"]["plain"] or w["repr"]["glue"]
            or only(b.peers(w["at"], LEND)) != j
            or only(b.peers(w["at"], "Assignment")) != i):
        return
    e = b.events[j]
    if shared != (e["kind"] == "Shared") or e["fields"]:
        return
    if not obj:
        return j if reference(b, j) == i else None
    # A shared reborrow through a dyn reference can lack a BorrowIndex.
    # Validate its own region and independently observe the Ref store.
    v = b.v[w["place"]["local"]]
    if (shared and e["loan"] is None and issue_store(b, j) == i and v["immutable_ref"]
            and v["ref"] and v["copy_type"] and v["ty"] == plain(w["type"])
            and b.v[e["place"]["local"]]["immutable_ref"]
            and e["place"]["projection"] == ["deref"]
            and not any(q["at"] == e["at"] for q in b.raw["loans"])
            and tuple(e["at"]) in region_points(b.raw["inferred"].get(str(e["region"]), ""))):
        return j


def parent(b, step, ref):
    if step is None:
        return
    q = b.events[step]
    l = q["place"]["local"]
    j = only(b.defs[l])
    if (q["place"]["projection"] == ["deref"] and j is not None and sole(b, j) == step
            and b.v[l]["ty"] == plain(b.events[ref]["type"]) == plain(b.events[j]["type"])
            and b.v[l]["ref"] and b.v[l]["immutable_ref"] == (q["kind"] == "Shared")
            and b.v[l]["copy_type"] == b.v[l]["immutable_ref"] and not b.v[l]["needs_drop"]
            and b.events[j]["at"][0] == q["at"][0] and b.events[j]["at"][1] < q["at"][1]):
        return j


def recipient(b, c, position, ty):
    """Check the MIR formal and the corresponding HIR parameter, by slot."""
    name = parameter(c, position)
    raw = only(q for q in b.d.bodies.values() if q["name"] == c.block["callee"])
    if not name or not raw or raw["kind"] != "Fn":
        return
    formal = raw["vars"][position]
    debug = only(formal.get("names", ()))
    arg = only(h for h in b.d.hir["parameter"] if h[4:] == (raw["body"], position - 1))
    if not arg or not debug:
        return
    src = debug["source"]
    definition = only(r for r in b.d.hir["definition"] if r[4] == raw["body"] and r[:2] == arg[:2])
    if (not definition or definition[-1] != name or name != b.d.source[arg[0]:arg[1]].decode()
            or debug["place"] != {"local": position, "projection": []}
            or debug["name"] != name or src != formal["source"] or src["span"] != list(arg[:2])
            or src["callsite"] != src["span"] or src["macros"] or src["lowering"]
            or formal["ty"] != ty or not formal["ref"] or formal["needs_drop"]
            or formal["copy_type"] != formal["immutable_ref"] or formal["immutable_ref"] == ty.startswith("&mut ")):
        return
    return name + " in " + c.target()


def through_call(b, issue, sent):
    """No missing point from the particular Ref to this call in the same block."""
    e = b.events[issue]
    bb, lo = e["at"]
    end, hi = b.events[sent]["at"]
    if bb != end or lo >= hi:
        return False
    regions = b.raw["inferred" if e["loan"] is None else "indexed"]
    points = set(region_points(regions.get(str(e["region"]), "")))
    return all((bb, i) in points for i in range(lo, hi + 1))


def conversion(b, c, number):
    if (not ordinary(b, c) or c.written[-1] != "call" or c.block.get("method")
            or c.function != c.target() or c.block["callee"] != c.target() or c.site["lowering"]
            or c.site["line"] != c.written[2] or c.block["cleanup"] or not c.block["real"]
            or not c.block["checked"] or b.events[c.result]["successor"] not in c.block["checked_targets"]
            or c.result != only(b.peers(c.block["end"], "CallResult"))):
        return
    position = c.written_position(number)
    if not position:
        return
    slot, arity = position
    arg = c.argument(slot - 1)
    site = c.block["arguments"][slot - 1]
    span = list(arg[:2])
    sent = c.args[number]
    if (b.events[sent]["ordinal"] != number or b.events[sent]["at"] != c.block["end"]
            or site["span"] != span or site["callsite"] != span or site["macros"] or site["lowering"]
            or b.site(sent) != c.site or not c.written[7] < span[0] < span[1] < c.written[1]
            or not (arg[2] == arg[3] == site["line"] == c.written[2])
            or any(q[4] == b.owner and q[0] <= c.written[0] < c.written[1] <= q[1]
                   for q in b.d.hir["leg"] + b.d.hir["cycle"])):
        return
    end = movement(b, sent, "Call")
    if end is None:
        return
    v = b.v[b.events[sent]["place"]["local"]]
    shared = v["immutable_ref"]
    prefix = "&" if shared else "&mut "
    if not v["ty"].startswith(prefix):
        return
    out = v["ty"][len(prefix):]
    obj = out.startswith("dyn ")
    mode, after = "direct", ()
    if b.events[end]["op"] == "Ref":
        post = borrow(b, end, shared)
        first = parent(b, post, end)
        mode, after = "reborrow", (post, end)
    else:
        first = end
        w = b.events[end]
        m = only(b.peers(w["at"], READS))
        if m is None:
            return
        e = b.events[m]
        if obj and plain(e["type"]) == v["ty"]:
            # This implicit adjustment has exactly the same erased
            # object type, but distinct region variables on the two sides.
            if (w["op"] != "Cast" or not w.get("unsize_ref") or w["unsize_slice"]
                    or w["auto_ref"] or w["aggregate"] or w["constant"] or e["ordinal"]
                    or w["type"] == e["type"] or only(b.peers(w["at"], "Assignment")) != end):
                return
            j = movement(b, m, "Cast")
            if j is None:
                return
            post = borrow(b, j, shared, obj=True)
            first = parent(b, post, j)
            mode, after = "lifetime", (post, j, m, end)
    if first is None:
        return
    primary = unsize(b, first)
    if not primary:
        return
    stored, take, immutable, original, ty, noun = primary
    w = b.events[first]
    if (immutable != shared or ty != v["ty"] or movement(b, take, "Cast") != stored
            or only(b.peers(w["at"], "Assignment")) != first
            or obj != (noun == "trait object reference") or obj and not re.fullmatch(r"dyn [\w:]+", out)):
        return
    view = "trait-object" if obj else "slice"
    seen = [q for q in b.raw.get("shared_array_coercions", ()) if q["at"] == w["at"]]
    if shared and not obj:
        # The optional typed table requires equal (un-erased) element
        # types. References in the array can have different regions.
        expected = {"at": w["at"], "place": w["place"], "source": b.events[take]["place"]}
        if seen != [expected] and (seen or not original.startswith("[&")):
            return
    elif seen:
        return
    adjust = borrow(b, stored, shared)
    address_store = parent(b, adjust, stored)
    if address_store is None:
        return
    start = borrow(b, address_store, shared)
    if start is None:
        return
    loans = (start, adjust, after[0]) if after else (start, adjust)
    if (len({b.events[i]["region"] for i in loans}) != len(loans)
            or not all(through_call(b, i, sent) for i in loans)):
        return
    src = b.events[start]["place"]
    if (src["projection"] not in ([], ["deref"])
            or b.v[src["local"]]["ty"] != (prefix if src["projection"] else "") + original):
        return
    actual = b.site(start)["span"]
    if (not span[0] == actual[0] < actual[1] <= span[1] or (mode == "direct") != (actual == span)
            or not only(q for q in b.d.hir["address"] if q[4] == b.owner and list(q[:2]) == actual)
            or any(not source(b, i, actual) for i in (start, address_store, adjust, stored))
            or any(not source(b, i, span) for i in (take, first, *after))):
        return
    text = b.source(start)
    if not text.startswith(prefix) or (shared and text.startswith("&mut ")):
        return
    dest = recipient(b, c, slot, v["ty"])
    if not dest:
        return
    written = None
    if after:
        # Use the exact spelling of the as target in this HIR argument.
        # The type of the view itself was established by Unsize.
        suffix = b.d.source[actual[1]:span[1]].decode()
        written = suffix.removeprefix(" as ")
        simple = prefix + "dyn " + out.split("::")[-1] if obj and "::" in out else v["ty"]
        if suffix == written or written not in (simple, v["ty"]):
            return
    route = (start, address_store, adjust, stored, take, first, *after, sent, c.result)
    # A lifetime-only adjustment after the written cast is a premise,
    # never another student-visible conversion, operand or store.
    steps = ((first, "converted reference stored"), (take, "reference supplied for conversion"),
             (sent, "converted argument received"))
    return Argument(c, slot, arity, text, dest, written, shared, start, view, mode, route, steps)


def receipt(a):
    kind = "immutable" if a.shared else "mutable"
    if a.cast_type:
        article = "an" if a.shared else "a"
        return [f"Rust converts {a.address} to a temporary {a.cast_type}.",
                f"{a.recipient} receives {article} {kind} reborrow of it."]
    return [f"{a.address} becomes a temporary {kind} {a.view} reference.",
            f"{a.recipient} receives it."]


def possible(text):
    return " becomes a temporary " in text or "Rust converts &" in text


def agree(t, a, before, after):
    """Check the entire occurrence, including tails on co-located marks."""
    refs = []
    parts = receipt(a)
    for seq, head, tail in zip(t.words, before, after, strict=True):
        if seq != [("", sentence) for sentence in head + parts + tail]:
            return
        refs.append([len(head), len(parts)])
    return (t.target, *refs)


def array_input(b, a):
    """Require the address of the exact HIR array, including each literal."""
    start = a.source
    lo, hi = b.site(start)["span"]
    array = only(r for r in b.d.hir["product_expr"]
                 if r[4] == b.owner and r[6] == "array" and lo < r[0] < r[1] == hi)
    if not array or not a.shared or a.view != "slice":
        return
    members = sorted(r for r in b.d.hir["member_expr"] if r[4:6] == array[4:6])
    if ([r[6] for r in members] != list(range(array[7]))
            or not all(array[0] < r[0] < r[1] < hi for r in members)):
        return
    return array, members, {r[:2] for r in b.d.hir["literal"] if r[4] == b.owner}


def identified(b, n, m):
    """Check the code token, column handle, declaration and source use together."""
    q = b.events[n]
    local = q["place"]["local"]
    key = m.binding
    name = column(b, local, m)
    if (not name or not key or not dot(b, n, m) or not m.handle or key.name != b.root(local)
            or key not in b.d.declared[m.handle] or m.symbols[1]
            or not only(t for t in b.target if t.m.role == "header" and t.m.handle == m.handle
                        and t.m.symbols == m.symbols and t.m.column == name)
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    a, z = b.site(n)["span"]
    u = only(u for u in b.d.hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z)
    if (u and u[5:7] == (key.start, key.stop) and u[-1] == key.name
            and {u[:2], u[5:7]}.issubset(b.d.tokens.get(m.handle, ()))
            and resolved_use(b, local, [a, z], q["k"] == "Copy")):
        return name


def element(b, a, t):
    """A Copy dot belongs to one component. Prove that this Copy feeds
    the array, the loan is of that array, and the slot is this argument."""
    product = array_input(b, a)
    if not product:
        return
    array, members, literals = product
    p = b.events[a.source]["place"]
    k = only(b.defs[p["local"]])
    if (k is None or p["projection"] or sole(b, k) != a.source or not source(b, k, list(array[:2]))):
        return
    w = b.events[k]
    aggregate = w["aggregate"]
    j = only(b.peers(w["at"], "Move"))
    if (j is None or w["op"] != "Aggregate" or w["place"] != p or not aggregate
            or aggregate["kind"] != "array" or aggregate["arity"] != len(members)):
        return
    move = b.events[j]
    pos = move["ordinal"]
    if (move["op"] != "Aggregate" or not move["move_out"] or not 0 <= pos < len(members)
            or aggregate["constants"] != [i for i in range(len(members)) if i != pos]
            or any((r[:2] in literals) == (i == pos) for i, r in enumerate(members))):
        return
    slot = b.definition(j)
    if slot is None or sole(b, slot) != j:
        return
    store = b.events[slot]
    n = only(b.peers(store["at"], "Copy"))
    if (n is None or store["op"] != "Use" or store["constant"]
            or store["type"] != move["type"] or not source(b, n, list(members[pos][:2]))):
        return
    read = b.events[n]
    name = identified(b, n, t.m)
    if (not name or name != b.source(n) or read["place"]["projection"] or not read["copy_type"]
            or read["op"] != "Use" or read["ordinal"] or read["type"] != store["type"]
            or store["place"] != move["place"] or store["fields"] or move["fields"]
            or not source(b, slot, list(members[pos][:2])) or b.site(k) != b.site(j)
            or only(b.peers(w["at"], READS)) != j or only(b.peers(store["at"], READS)) != n):
        return
    hit = agree(t, a, ([f"This copies the value in {name}."], [f"Copy from {name}."]), ([], []))
    if hit:
        return hit, (n, slot, j, k)


def named(b, a, t):
    p = b.events[a.source]["place"]
    m = t.m
    name = identified(b, a.source, m)
    if (not name or p["projection"] or subject(b, a.source, m) != name
            or not unique_path(b, a.source, m, "") or not a.shared and not mut_required(b, m, p)):
        return
    prefix = "&" if a.shared else "&mut "
    if a.address != prefix + m.binding.name:
        return
    a = replace(a, address=prefix + name)
    kind = "immutable" if a.shared else "mutable"
    start = f"The {kind} borrow of {name} starts here"
    short = f"{name} borrowed ({kind}"
    callee = a.call.target()
    need = "" if a.shared else "requires mut on " + name
    before = ([start + (f" ({need})" if need else "") + "."],
              [short + (f", {need}" if need else "") + ")."])
    after = ([f"The {kind} borrow of {name} ends when {callee} returns."],
             [f"The {kind} borrow of {name} ends on return from {callee}."])
    hit = agree(t, a, before, after)
    if hit:
        return hit, ()
    formatting = formatted(b, a.call)
    if formatting:
        issue, mac = formatting
        after[0].append(f"{mac} borrows {callee}’s result immutably for formatting.")
        after[1].append(f"{mac} borrows {callee}’s result immutably.")
        hit = agree(t, a, before, after)
        if hit:
            return hit, (issue,)


def formatted(b, c):
    n = sole(b, c.result)
    if (n is not None and (mac := formatting_macro(b, n))
            and b.events[n]["place"] == b.events[c.result]["place"]
            and b.site(n)["span"] == c.site["span"] and issue_store(b, n) is not None):
        return n, mac[1] + "!"


def promoted(b, a, t):
    product = array_input(b, a)
    if not product:
        return
    _, members, literals = product
    if not all(r[:2] in literals for r in members):
        return
    p = b.events[a.source]["place"]
    previous = only(b.defs[p["local"]])
    if (p["projection"] != ["deref"] or previous is None or sole(b, previous) != a.source
            or b.site(previous) != b.site(a.source)):
        return
    w = b.events[previous]
    ref = only(q for q in b.raw.get("const_refs", ()) if q["at"] == w["at"])
    if (w["op"] != "Use" or not w["constant"] or w["place"]["projection"] or not ref
            or ref["origin"] != "promoted" or ref["place"] != w["place"] or ref["static"]):
        return
    c = a.call
    fn, m = c.target(), t.m
    if m.role == "arrow":
        target = b.d.temp_bindings.get(m.endpoints[1])
        if (m.binding or m.column or m.handle or m.endpoints[0] or not target or target.body != b.body
                or b.events[c.result]["place"] != {"local": target.local, "projection": []}
                or (target.start, target.stop) != c.written[:2]
                or m.symbols != (fn, target.name)
                or not only(u for u in b.lines[m.line] if u.m.endpoints == m.endpoints
                            and u.m.lane == m.lane and u.m.symbols == m.symbols and logo(c, u.m))):
            return
        hit = agree(t, a, ([f"This temporary receives the value returned by {fn}."],
                           [f"This temporary holds {fn}’s result."]), ([], []))
        if hit:
            return hit, (previous,)
        return
    if m.role != "fn" or m.endpoints != (None, None) or m.binding or m.column or not m.handle:
        return
    data = formatted(b, c)
    if not data:
        return
    issue, mac = data
    if m.symbols == (fn, "") and logo(c, m):
        after = ([f"{mac} borrows {fn}’s result immutably for formatting."],
                 [f"{mac} borrows {fn}’s result immutably."])
    elif m.symbols == (mac, ""):
        lo, hi = b.site(issue)["callsite"]
        if (not lo < c.written[0] < c.written[1] < hi
                or (lo, lo + len(mac)) not in b.d.tokens.get(m.handle, ())
                or b.d.source[lo:lo+len(mac)].decode() != mac):
            return
        after = ([f"{mac} uses an immutable reference to {fn}’s result for formatting."],
                 [f"Format through an immutable reference to {fn}’s result in {mac}."])
    else:
        return
    hit = agree(t, a, ([], []), after)
    if hit:
        return hit, (previous, issue)


def attach(b, a):
    n = a.source
    local = b.events[n]["place"]["local"]
    if b.events[n]["place"]["projection"]:
        carrier = promoted
    else:
        carrier = element if b.scratch(local) else named
    for t in b.lines[written_row(b, n)]:
        m = t.m
        if (m.lane or not m.hit or m.line != m.end or not possible(m.words[0])
                or not all(on_site(b, i, m) for i in a.route)):
            continue
        match = carrier(b, a, t)
        if match:
            yield match


def converted_arguments(b):
    if not any(possible(t.m.words[0]) for t in b.target):
        return
    pending = {}
    for i in b.kind["CallResult"]:
        c = call(b, i)
        if not c:
            continue
        for ordinal in c.args:
            a = conversion(b, c, ordinal)
            if not a:
                continue
            chosen = only(attach(b, a))
            if chosen:
                hit, extra = chosen
                pending.setdefault(hit[0], []).append((hit, a, extra))
    for choices in pending.values():
        if len(choices) != 1:
            continue
        hit, a, extra = choices[0]
        for n, reason in a.steps:
            if b.rows[n]["rule"] or b.reasons[n]:
                continue
            # Cite the conversion alone for its two operations. The
            # delivery also needs the antecedent of "it" on this mark.
            cite = hit if n == a.route[-2] else (hit[0], [hit[1][0], 1], [hit[2][0], 1])
            b.record([n], [cite], reason, via=[q for q in (*extra, *a.route) if q != n], unbound="fn")
