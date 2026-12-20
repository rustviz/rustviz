"""The result supplying a return tracking sentence may be elsewhere.

Use existing readers for the antecedent, then check the storage of the
actual operand of _0. Keep the delivery, both contributors to a joined
hover and the cut separately addressable in the evidence.
"""
from html import unescape

from rv3_borrows import issue_store
from rv3_boundaries import edges
from rv3_contact import column, on_site
from rv3_inventory import loc
from rv3_link_index import subscript
from rv3_link_indexed_returns import captions, chain
from rv3_link_o_projections import binding
from rv3_link_o_subscripts import combined
from rv3_link_return_evidence import checked, contains, previous, receipt, segment, storage
from rv3_link_return_sources import CUT, LIVE, exact
from rv3_observe import only
from rv3_paths import check_path, written_row


def cuts(b, o, via):
    """Require even the intermediate reborrows' own distinct storage cuts."""
    extra = []
    for i in via[::2]:
        leg = segment(b, i, o.issue)
        if not leg or receipt(b, issue_store(b, i)) != i:
            return
        n = storage(b, i, leg + o.path)
        if n is None or n in extra or n == o.cut:
            return
        extra.append(n)
    return extra


def returned_parameter(b, o, q):
    """The source parameter's Return dot accompanies one exact caller arrow."""
    steps = chain(b, q)
    if not steps or steps[-2:] != [o.issue, o.store]:
        return
    l = b.events[q.loan]["place"]["local"]
    end = b.sites[loc(o.path[-1])]
    line = end["line"]
    extra = cuts(b, o, steps[:-2])
    marks = only(h for t in b.participants[l] if t.m.line == q.op[2]
                 and (h := captions(b, q, steps, t)))
    if (not marks or extra is None or b.defs[l] or not b.v[l]["arg"]
            or b.events[q.loan]["place"]["projection"] != ["deref"]
            or not contains(b, q.loan, o.path) or b.d.source[end["span"][0]-1:end["span"][0]] != b"}"
            or not combined(b, marks[0]) or any(not b.by_target[m[0]].m.hit for m in marks)):
        return
    start = b.by_target[marks[0][0]].m
    arrow = b.by_target[marks[-1][0]].m
    label = start.column
    final = "The returned mutable reference stays valid."
    pair = [[f"Parameter {label} goes out of scope when the function returns.", CUT, final],
            [f"{label} goes out of scope on return.", CUT, final]]
    t = only(u for u in b.participants[l] if u.m.line == line and u.m.role == "dot")
    if (t and t.m.hit and t.m.end == line and not t.m.lane and not b.d.stroke_lanes.get(t.m.id)
            and t.m.binding == start.binding and binding(b, t.m.binding, l)
            and t.m.handle == start.handle and t.m.endpoints == start.endpoints
            and t.m.symbols == start.symbols and arrow.symbols == (start.symbols[0], "caller")
            and column(b, l, t.m) == label and check_path(b, o.issue, t.m, "")
            and t.words == [[("", x) for x in seq] for seq in pair]):
        # The dot is at the end of the body even if the return
        # expression itself was on an earlier line.
        # The last-use clause is on the dot and the receiver on its glyph.
        # Check both physical contributions; the viewer also requires both.
        body, glyph, delivery = marks
        dot = b.by_target[body[0]]
        for index, (role, mark) in enumerate((("dot", body), ("call", glyph))):
            m = b.by_target[mark[0]].m
            node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == m.id)
            if (m.role != role or node is None or any(unescape(node.get("data-tooltip-" + attr, "")) != words[index][1]
                    for attr, words in zip(("text", "brief"), dot.words, strict=True))):
                return
        last = only(b.peers(b.events[q.loan]["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if last is None:
            return
        return ([(body[0], [0, 1], [0, 1]), glyph, delivery, (t.target, [0, 3], [0, 3])],
                [*q.inputs(), q.result, *steps, last, *extra],
                dict(rows={line: "parameter exit at the end of this return path"}))


def full(b, hit):
    t = b.by_target[hit[0]]
    return (t.target, *[[0, len(words)] for words in t.words])


def projections(b, o, reader):
    """The subscript reader checks all words and intermediate kills.
    Its citation deliberately stops before the singular tracking cut.
    """
    for j in b.kind["Borrow"]:
        plain = reader.plain_static(b, j)
        if plain:
            cite, via = plain
            if via[-1] == o.cut and o.issue in via and o.store in via:
                yield [full(b, cite)], [j, *via[:-1]], dict(unbound="fn")
        static = reader.static(b, j)
        if not static:
            continue
        item, mutable, steps, via = static
        if not mutable or steps[-2:] != [o.issue, o.store]:
            continue
        ends = reader.cuts(b, steps)
        if ends and ends[-1] == o.cut and (hit := only(reader.static_text(b, item, True, via + steps))):
            yield [full(b, hit)], via + steps + ends[:-1], dict(unbound="fn")
    for j in b.kind["CallResult"]:
        q = subscript(b, j)
        if not q or not (field := reader.field(b, q)):
            continue
        item, root, label, name, steps, via = field
        if steps[-2:] != [o.issue, o.store]:
            continue
        ends = reader.cuts(b, steps)
        if ends and ends[-1] == o.cut:
            pair = only(reader.field_text(b, item, root, label, name, via + steps))
            if pair:
                glyph, dot = pair
                yield [glyph, (dot[0], [2, 2], [2, 2])], via + steps + ends[:-1], {}


def joined(b, t, full, brief, glyph):
    """Match the *two physical nodes* and their dispatched reading."""
    point = t.m
    line = point.line
    mate = only(u for u in b.lines[line] if u.m.role == "call" and u.m.handle == point.handle)
    if (not mate or mate.m.end != line or not combined(b, (t.target, [0, 1], [0, 1]))
            or list(t.m.words) != [" ".join(full), " ".join(brief)] or mate.words != t.words
            or mate.m.binding != point.binding or mate.m.symbols != point.symbols):
        return
    for m, part in [(point, False), (mate.m, True)]:
        node = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == m.id)
        if node is None:
            return
        for attr, words in (("text", full), ("brief", brief)):
            expected = " ".join(s for j, s in enumerate(words) if (j in glyph) == part)
            if unescape(node.get("data-tooltip-" + attr, "")) != expected:
                return
    return mate.target


def joined_index(b, o, q, reader):
    path = reader.chain(b, q)
    base = reader.receiver(b, q)
    if not path or not base or path[:3] != (o.issue, o.store, 0):
        return
    item, root, label, evidence = base
    extra = cuts(b, o, path[-1])
    if (not root or not b.v[root]["arg"] or b.defs[root] or b.root(root) != label
            or not contains(b, q.loan, o.path) or extra is None):
        return
    t = only(t for t in b.participants[root] if t.m.role == "dot" and t.m.line == q.op[2])
    if (not t or not t.m.hit or t.m.end != t.m.line or t.m.symbols[1]
            or t.m.endpoints != (t.m.handle, None) or not binding(b, t.m.binding, root)
            or column(b, root, t.m) != label or t.m.symbols[0].partition("@")[0] != label):
        return
    if b.events[q.loan]["place"]["local"] == root:
        if len(b.defs[0]) != 2 or not t.m.lane:
            return
        first, glyph, cue = item, {0}, "In the Some arm, "
        main = ["this function returns a mutable reference to " + item + " by reborrowing the result of indexing.", CUT]
        brief = ["return a mutable reference to " + item + " (a reborrow).", CUT]
        op = [cue + main[0], *main[1:]]
        short = [cue + brief[0], *brief[1:]]
    else:
        if b.defs[0] != [o.store] or t.m.lane:
            return
        first, glyph, cue = b.d.source[slice(*q.op[6:8])].decode(), {0, 2}, ""
        op = [f"index_mut reborrows {first} mutably.", f"Rust uses a temporary mutable reference to access {item}.",
              f"This function returns a mutable reference to {item} by reborrowing the result of indexing.", CUT, LIVE]
        short = [f"Mutable reborrow of {first} for index_mut.", f"Temporary mutable reference for {item}.",
                 f"Return a mutable reference to {item} (a reborrow).", CUT, LIVE]
    if (any(not on_site(b, n, t.m) or not check_path(b, n, t.m, cue)
            for n in (q.loan, q.result, o.issue, o.store))
            or not b.d.on_branch(t.m)):
        return
    first_i = evidence[0]
    e = b.events[first_i]
    last = only(b.peers(e["at"], "ReferenceLastUse", dict(local=root, projection=[])))
    if (last is None or b.events[last]["also_defines"] or b.site(last) != b.site(first_i)
            or e["place"] != dict(local=root, projection=["deref"])):
        return
    last_word = "this" if cue else "This"
    noun, action = ("mutable", "last") if cue else ("Mutable", "Last")
    full = [f"{cue}Rust borrows *{label} mutably for {first}.",
            f"{cue}{last_word} is the last direct use of the caller’s reference in {label}.", *op]
    brief = [f"{cue}{noun} borrow of *{label} for {first}.",
             f"{cue}{action} direct use of parameter {label}.", *short]
    mate = joined(b, t, full, brief, glyph)
    if mate is not None:
        # Cite each contributor at the position of the words it supplied.
        cites = [(mate, [0, 1], [0, 1]), (t.target, [1, 1], [1, 1])]
        if 2 in glyph:
            cites.append((mate, [2, 1], [2, 1]))
        start = 3 if 2 in glyph else 2
        cites.append((t.target, [start, len(full)-start], [start, len(brief)-start]))
        return (cites,
                [*evidence, *path[-1], o.issue, o.store, last, *extra], {})


def indexes(b, o):
    try:
        import rv3_link_o_subscripts_outputs as fields
        import rv3_link_o_subscripts_received as indexed
    except ModuleNotFoundError as error:
        if error.name not in ("rv3_link_o_subscripts_received", "rv3_link_o_subscripts_outputs"):
            raise
        return
    if found := only(projections(b, o, fields)):
        return found
    for n in b.kind["CallResult"]:
        q = subscript(b, n, nested=True)
        if not q or not q.mutable or not checked(b, b.events[n]["at"][0]):
            continue
        e = b.events[n]
        if (not e["successor"] or edges(b, e["at"]) != [tuple(e["successor"])]
                or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}):
            continue
        hit = returned_parameter(b, o, q) or joined_index(b, o, q, indexed)
        if hit:
            return hit


def unwrap(b, o):
    """Direct call-result arrow, or a two-Ref delivery at the supplying
    receiver. The latter needs the actual get_mut -> unwrap chain.
    """
    from rv3_calls import call
    from rv3_link_call_refs import endpoint, returned
    for n in b.kind["CallResult"]:
        e = b.events[n]
        if (e["callee"] != "std::option::Option::<T>::unwrap" or not checked(b, e["at"][0])
                or not (proof := returned(b, n))):
            continue
        c, i, w = proof
        if (not c.written or not e["successor"] or not c.block.get("method") or c.function != "unwrap" or set(c.args) != {1}
                or c.written[:2] != tuple(b.site(o.issue)["span"]) or c.site != b.site(o.issue)
                or b.pred.get(tuple(e["successor"])) != {tuple(e["at"])}
                or edges(b, e["at"]) != [tuple(e["successor"])]
                or only(h for h in b.d.hir["application"] if h[4] == b.owner and h[8] == c.written[8]
                        and b.d.source[slice(*h[6:8])] == b"unwrap") != c.written):
            continue
        arg = c.args[1]
        upstream = b.definition(arg)
        prior = call(b, upstream) if upstream is not None else None
        if (not prior or prior.result != upstream or not prior.written or not c.argument(0)
                or prior.written[:2] != c.argument(0)[:2] or not checked(b, prior.block["end"][0])
                or b.events[arg]["k"] != "Move" or b.events[arg]["type"] != b.events[upstream]["type"]
                or not b.events[arg]["move_out"] or not b.reaches(upstream, arg)):
            continue
        via = [upstream, arg, n, i, w]
        if (i, w) == (o.issue, o.store):
            for t in b.lines[written_row(b, n)]:
                m = t.m
                cue = "When Rust matches None, "
                if (not m.hit or m.lane or m.binding or m.column or b.d.stroke_lanes.get(m.id)
                        or not endpoint(b, c, w, [], m)
                        or not all(on_site(b, j, m) and check_path(b, j, m, cue) for j in via)):
                    continue
                hit = exact(t, cue, ["the return value gets a mutable reference by reborrowing unwrap’s result.", CUT],
                            ["the return value gets a reborrow of unwrap’s result.", CUT])
                if hit:
                    return [hit], via, dict(unbound="arrow")
        elif previous(b, o.issue) == i and b.site(i) == b.site(o.issue):
            intermediate = cuts(b, o, [i, w])
            if intermediate and (hit := slice_input(b, prior, o)):
                refs, start = hit
                return refs, [*start, *via, *intermediate, o.issue, o.store], {}


def slice_input(b, c, o):
    from rv3_lending import receiver_chain
    from rv3_link_issuance import reference
    from rv3_link_return_evidence import source
    from rv3_contact import resolved_use
    if (c.block["callee"] != "core::slice::<impl [T]>::get_mut" or b.defs[0] != [o.store]
            or not c.block.get("method") or len(c.args) != 1 or c.function != "get_mut"):
        return
    for i in b.kind["Borrow"]:
        e = b.events[i]
        l = e["place"]["local"]
        j = reference(b, i)
        if (j is None or not b.v[l]["arg"] or b.defs[l] or e["place"]["projection"] != ["deref"]
                or not resolved_use(b, l, b.site(i)["span"], True) or not contains(b, i, o.path)
                or not source(b.site(i)) or not (route := receiver_chain(b, i, j))):
            continue
        method, slot, path, conversions = route
        if (method.result != c.result or slot != 1 or len(path) != 7 or conversions != [path[3]]
                or b.events[path[3]]["callee"] != "std::ops::DerefMut::deref_mut"):
            continue
        reserve, store, operand = path[-3:]
        q = b.events[reserve]
        if (q["k"] != "Reservation" or q["kind"] != "Mut { kind: TwoPhaseBorrow }"
                or reference(b, reserve) != store or b.definition(operand) != store
                or q["at"] != b.events[path[3]]["successor"]
                or b.raw["loans"][q["loan"]].get("activate") != c.block["end"]):
            continue
        act = only(n for n in b.peers(c.block["end"], "Activation", q["place"])
                   if b.events[n]["loan"] == q["loan"])
        last = only(b.peers(e["at"], "ReferenceLastUse", dict(local=l, projection=[])))
        if act is None or last is None or b.events[last]["also_defines"] or b.site(last) != b.site(i):
            continue
        for t in b.participants[l]:
            m = t.m
            name = b.root(l)
            if (m.role != "dot" or not m.hit or not name or m.line != m.end or m.lane
                    or m.endpoints != (m.handle, None) or m.symbols[0].partition("@")[0] != name
                    or m.symbols[1] or not binding(b, m.binding, l) or column(b, l, m) != name
                    or not all(on_site(b, k, m) and check_path(b, k, m, "") for k in (*path, o.issue))):
                continue
            full = [f"get_mut borrows *{name} mutably.",
                    f"This is the last direct use of the caller’s reference in {name}.",
                    "The return value receives a mutable reference to the target of unwrap’s result.", CUT, LIVE]
            brief = [f"Mutable borrow of *{name} for get_mut.", f"Last direct use of parameter {name}.",
                     "Store a mutable reference to the target of unwrap’s result in the return value.", CUT, LIVE]
            # The dot supplies the entire receipt. A coincident method
            # icon can repeat the receiver clause, never the return.
            mate = only(u for u in b.lines[m.line] if u.m.role == "call" and u.m.handle == m.handle)
            if (not mate or mate.m.line != mate.m.end or not mate.m.hit or mate.m.lane or mate.words != t.words
                    or mate.m.endpoints != m.endpoints or mate.m.symbols != m.symbols or mate.m.binding != m.binding
                    or mate.m.column != m.column or b.d.stroke_lanes.get(m.id) or not check_path(b, i, mate.m, "")):
                continue
            dot, glyph = (only(el for el in b.d.panel.iter() if el.get("data-rv-id") == item.id)
                          for item in (m, mate.m))
            if (dot is None or glyph is None or dot.tag.rsplit("}", 1)[-1] != "circle"
                    or glyph.tag.rsplit("}", 1)[-1] != "use" or not dot.get("cx") or not dot.get("cy")
                    or (dot.get("cx"), dot.get("cy")) != (glyph.get("x"), glyph.get("y"))
                    or float(dot.get("cx")) != b.d.axes.get(m.handle)
                    or float(dot.get("cy")) + 5 != b.d.baselines.get(m.line)
                    or any(el.get("transform") or el.get("data-hash") != m.handle for el in (dot, glyph))):
                continue
            if (all(unescape(dot.get("data-tooltip-" + attr, "")) == " ".join(seq)
                    and unescape(glyph.get("data-tooltip-" + attr, "")) == seq[0]
                    for attr, seq in (("text", full), ("brief", brief)))
                    and list(m.words) == [" ".join(full), " ".join(brief)]
                    and (hit := exact(t, "", full, brief))):
                return [hit, (mate.target, [0, 1], [0, 1])], [*path, last, act]
