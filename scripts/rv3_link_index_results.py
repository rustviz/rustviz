"""A receipt after indexing, distinct from the borrow of the collection.

Read both styles on the exact call and its companion dot. For a copy
check the normal result, its one dereference, the scratch assignment
and that value's actual destination. A checked update uses the copy as
an input. It writes the sum, never that input directly.
"""
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased
from rv3_calls import call
from rv3_contact import on_site, resolved_use
from rv3_inventory import region_points
from rv3_link_index import receiver_pair, subscript
from rv3_link_index_copies import selected
from rv3_link_index_receivers import same_loan
from rv3_link_index_replacements import captions, trace
from rv3_link_issuance import at_lender, subject, unique_path
from rv3_link_o_subscripts import typed
from rv3_link_patterns import path_to
from rv3_link_question_moves import indexed
from rv3_link_updates import dot, update
from rv3_observe import only
from rv3_paths import check_path
from rv3_transfers import using
from rv3_writes import written


def reference(b, q):
    n = q.result
    e, loan = b.events[n], b.events[q.loan]
    first = e["successor"]
    place = loan["place"]
    l = place["local"]
    v = b.v[l]
    if (not first or first[1] or b.pred[tuple(first)] != {tuple(e["at"])}
            or b.blocks[first[0]]["cleanup"] or not b.blocks[first[0]]["real"]
            or not path_to(b, q.loan, n) or not same_loan(b, loan)
            or loan["loan"] is None or loan["fields"] or e["fields"]
            or b.site(q.stage) != b.site(q.loan) or b.site(q.moved) != b.site(n)
            or v["guard_ref"] or v["immutable_ref"]
            or place["projection"] != (["deref"] if v["ref"] else [])
            or not resolved_use(b, l, list(q.op[6:8]), True)
            or b.source(q.loan) != b.root(l)):
        return
    unit = erased(e["type"]).removeprefix("&mut " if q.mutable else "&")
    vec = f"std::vec::Vec<{unit}>"
    via = typed(b, q)
    if via and v["ty"] == ("&mut " if v["ref"] else "") + vec:
        return [q.loan, *via], "vec"
    # HashMap's Index takes a shared key. The selection caption
    # does not name the key. Require the argument and its actual type.
    c = call(b, n)
    k = c.args.get(2)
    if (q.mutable or k is None or v["ref"] or loan["kind"] != "Shared"
            or not b.blocks[e["at"][0]]["real"] or b.blocks[e["at"][0]]["cleanup"]):
        return
    key = b.definition(k)
    key_ty = erased(b.events[k]["type"])
    if (key is None or not key_ty.startswith("&") or key_ty.startswith("&mut ")
            or b.events[key]["op"] != "Ref" or b.events[k]["fields"]
            or v["ty"] != f"std::collections::HashMap<{key_ty[1:]}, {unit}>"
            or erased(b.events[q.stage]["type"]) != "&" + v["ty"]
            or b.site(k) != b.site(n) or b.events[k]["ordinal"] != 2
            or not only(h for h in b.d.hir["address"] if h[4] == b.owner and h[:2] == q.op[10:12])):
        return
    return [*q.inputs(), n, k, key], "map"


def slots(b, q):
    l = b.events[q.loan]["place"]["local"]
    row = [t for t in b.participants[l] if t.m.line == q.op[2]]
    glyph = only(t for t in row if t.m.role == "call")
    if not glyph or glyph.m.lane or not glyph.m.hit:
        return
    point = only(t for t in row if t.m.role == "dot" and t.m.handle == glyph.m.handle
                 and t.words == glyph.words)
    if (not point or not point.m.hit or point.m.words != glyph.m.words
            or point.m.binding != glyph.m.binding or not glyph.m.binding
            or point.m.symbols != glyph.m.symbols or glyph.m.symbols[0].partition("@")[0] != b.root(l) or glyph.m.symbols[1]
            or point.m.endpoints != glyph.m.endpoints or point.m.column != glyph.m.column
            or q.op[6:8] not in b.d.tokens[point.m.handle]
            or (glyph.m.binding.start, glyph.m.binding.stop) not in b.d.tokens[point.m.handle]):
        return
    return point, glyph


def written_element(b, q):
    """One use of the exact reference, either straight or after a check."""
    e = b.events[q.result]
    p = dict(e["place"], projection=["deref"])
    l = p["local"]
    i = only(k for k in b.defs[l] if b.events[k]["place"] == p)
    if i is None or set(b.defs[l]) != {i, q.result}:
        return
    store = b.events[i]
    op = written(b, i)
    w = only(b.peers(store["at"], "ReferentWrite", p))
    if (not op or op[6:8] != q.op[:2] or op[2] != op[3] or w is None
            or store["fields"] or store["op"] != "Use" or store["repr"]["glue"]
            or store["successor"] or b.events[w]["successor"] or b.site(i) != b.site(w)
            or not path_to(b, q.result, i) or b.site(i)["macros"]
            or b.site(i)["span"] != b.site(i)["callsite"]
            or erased(e["type"]) != "&mut " + erased(store["type"])):
        return
    if op[-1] == "assign":
        if b.users[l] or not b.reaches(q.result, i) or list(op[:2]) != b.site(i)["span"]:
            return
        via = []
    elif op[-1] == "update" and (info := update(b, i)):
        edit, ids, read = info
        if (edit != op or ids[2:] != [w] or not path_to(b, q.result, read)
                or not b.reaches(q.result, read)):
            return
        via = [ids[1], read]
    else:
        return
    return i, w, via


def delivery(b, q, stage, l):
    """Recover the complete application or the exact HIR right side."""
    v = b.events[stage]
    mv = sole(b, stage)
    if mv is not None and (c := call(b, mv)):
        e = b.events[mv]
        ordinal = e["ordinal"]
        pos = c.written_position(ordinal)
        if (not pos or not c.written or c.written[2:4] != q.op[2:4]
                or e["k"] != "Move" or e["place"] != v["place"] or not e["move_out"]
                or not e["copy_type"] or e["type"] != v["type"] or e["fields"]
                or c.args.get(ordinal) != mv or not (arg := c.argument(ordinal - 1)) or arg[:2] != q.op[:2]
                or c.block["arguments"][ordinal - 1]["span"] != list(q.op[:2])
                or not path_to(b, stage, mv) or c.site["macros"] or c.site != b.site(mv)
                or c.site["callsite"] != c.site["span"]):
            return
        return f"for argument {pos[0]} of {c.function}", [mv, c.result], []
    op = only(h for h in b.d.hir["operation"] if h[4] == b.owner
              and h[-1] in ("assign", "update") and h[10:12] == q.op[:2])
    if not op:
        return
    left = only(t for n in b.kind["CallResult"] if (t := subscript(b, n))
                and t.mutable and t.op[:2] == op[6:8])
    if (not left or not (data := reference(b, left)) or not (write := written_element(b, left))
            or not path_to(b, stage, left.result)):
        return
    i, w, chain = write
    if written(b, i) != op or not path_to(b, left.result, i):
        return
    via = [*data[0], i, w, *chain]
    if op[-1] == "assign":
        if (mv is None or using(b, i) != mv or b.events[mv]["place"] != v["place"]
                or b.events[mv]["k"] != "Move" or not b.events[mv]["move_out"]
                or not b.events[mv]["copy_type"] or b.events[mv]["type"] != v["type"]):
            return
        return "into " + left.text, via, [mv]
    if len(chain) != 2:
        return
    operand, old = chain
    sum_at = b.events[old]["at"]
    calc = only(b.peers(sum_at, "Assignment"))
    add = only(b.peers(sum_at, "Copy", v["place"]))
    check = only(b.peers(b.blocks[sum_at[0]]["end"], "Move", v["place"]))
    if (calc is None or add is None or check is None or b.events[calc]["operator"] != "AddWithOverflow"
            or not b.events[add]["copy_type"] or b.events[add]["ordinal"] != 1
            or b.events[add]["op"] != "Operator" or not path_to(b, stage, add)
            or b.events[check]["op"] != "ArithmeticCheck" or b.events[check]["ordinal"] != 2
            or set(b.users[l]) != {add, check} or b.events[add]["type"] != v["type"]):
        return
    return "to update " + left.text, [*via, add, calc, check], []


def occurrence(b, q, final):
    """Only the first normal edge of this operation can produce its result."""
    loan = b.events[q.loan]
    region = set(region_points(b.raw["indexed"].get(str(loan["region"]), "")))
    at = b.events[final]["at"]
    if not all(tuple(b.events[k]["at"]) in region for k in (q.loan, q.result, final)):
        return
    return only(j for j in b.peers(at, "LoanEnd") if edge_matches(b, q.loan, j)
                and not b.events[j]["imaginary"] and b.events[j]["successor"] == [at[0], at[1]+1])


def citations(b, q, points, seqs, cue, *, separate=(), success=False):
    t, _ = points
    if (not receiver_pair(b, q, t.m) and not (success and cue == "When ? succeeds, "
            and not t.m.lane and dot(b, q.loan, t.m))):
        return
    refs = []
    for carrier in points:
        m = carrier.m
        if (not subject(b, q.loan, m, roles=("dot", "call"))
                or not unique_path(b, q.loan, m, cue, distinguished=separate)
                or not all(at_lender(b, i, m) and check_path(b, i, m, cue)
                           for i in [*q.inputs(), q.result])):
            return
        spans = []
        for seq, wanted in zip(carrier.words, seqs, strict=True):
            width = len(wanted)
            pos = only(i for i in range(len(seq)-width+1) if seq[i:i+width] == wanted)
            if pos is None:
                return
            spans.append([pos, width])
        # A condition in an if-let chain may appear on the then lane.
        # Require the matching branch in the words of both surfaces
        # and cite only the independently anchored call in that case.
        if m.role == "dot" and not on_site(b, q.loan, m):
            if not cue or not m.lane:
                return
            continue
        refs.append((carrier.target, *spans))
    return refs


def success(b, q, ids, proof, points, owner, *, receipt=True):
    """The checked Continue arm supplies the exact String stored here."""
    from rv3_link_question_moves import preparation, converted
    from rv3_link_try import operator, alternatives

    d, runtime, mv, maker, end = proof
    t, glyph = points
    cue = "When ? succeeds, "
    if (indexed(b, maker) != [*q.inputs(), q.result, mv, ids[1]]
            or not dot(b, q.loan, t.m) or not all(dot(b, j, t.m) for j in ids)
            or not all(on_site(b, j, glyph.m) and check_path(b, j, glyph.m, cue)
                       for j in (*ids, d, runtime, mv, end))):
        return
    found = []
    for j in b.kind["CallResult"]:
        if not (op := operator(b, j)):
            continue
        c, arg, original = op
        arms = alternatives(b, c)
        if not arms:
            continue
        plus, minus, test = arms
        data = preparation(b, c, arg, original, plus)
        if not data or data[-1] != maker or not (tail := converted(b, c, plus, minus)):
            continue
        chain = [original, arg, j, *test, *plus, data[1], maker]
        if (not all(path_to(b, i, k) for i, k in ((original, j), (j, test[0]),
                    (plus[1], maker), (maker, q.loan)))
                or not all(bb["real"] and bb["checked"] and not bb["cleanup"]
                           and bb["targets"] == bb["checked_targets"]
                           for k in [*chain, *tail, *q.inputs(), *ids, d, end]
                           for bb in [b.blocks[b.events[k]["at"][0]]])):
            continue
        found.append([*chain, *tail])
    if not (via := only(found)):
        return
    # Include the extraction and non-Copy consequence, which have
    # different sentence boundaries in the two styles.
    explain = [(cue, "the value extracted by ? moves, leaving its old location empty."),
               ("", "This String value isn’t Copy."),
               (cue, f"Rust borrows {owner} mutably for {q.text}.")]
    brief = [(cue, "move from the success payload of ?."), ("", "Old location empty."),
             ("", "The success value from ? has a non-Copy type."),
             (cue, f"mutable borrow of {owner} for {q.text}.")]
    if receipt:
        explain.append((cue, f"indexing returns a mutable reference to {q.text}."))
        brief.append((cue, f"mutable reference to {q.text} from indexing."))
    drop_cue = "" if receipt else cue
    explain.extend([(drop_cue, f"Rust drops the old element of {owner} before storing the new one."),
                    (cue, f"the mutable borrow of {owner} ends here.")])
    brief.extend([(drop_cue, ("D" if receipt else "d") + f"rop the old element of {owner} before replacing it."),
                  (cue, f"the mutable borrow of {owner} ends.")])
    if t.words != [explain, brief]:
        return
    refs = citations(b, q, points, (explain, brief), cue, success=True)
    if refs and len(refs) == 2:
        return refs, via


def mutable(b, q, points, via):
    n = q.result
    t, glyph = points
    owner = subject(b, q.loan, glyph.m, roles=("call",))
    if not owner:
        return
    rec = f"ndexing returns a mutable reference to {q.text}."
    short = f"utable reference to {q.text} from indexing."
    if data := trace(b, n):
        _, _, ids, proof = data
        end = proof[4]
        if not same_loan(b, b.events[q.loan]) or occurrence(b, q, ids[1]) != end:
            return
        if cap := captions(b, *data, t):
            refs, _, chain = cap
            if not all(seq[-3][1] == ("I" if i == 0 else "M") + text
                       for i, (seq, text) in enumerate(zip(t.words, (rec, short), strict=True))):
                return
            return [n], refs, [*via, *ids, *proof, *chain]
        if len(proof) == 5 and (match := success(b, q, ids, proof, points, owner)):
            refs, chain = match
            return ids, refs, [*via, *ids, *proof, *chain]
        return
    write = written_element(b, q)
    if not write:
        return
    a, w, chain = write
    end = occurrence(b, q, a)
    cue = only(prefix for prefix, body in t.words[0] if body == f"Rust borrows {owner} mutably for {q.text}.")
    if (end is None or cue in (None, "On this path, ")
            or not all(on_site(b, j, glyph.m) and check_path(b, j, glyph.m, cue)
                       for j in (a, w, end, *chain))):
        return
    extra = [a, w, end, *chain]
    full = [("", f"This assignment changes an element of {owner}."),
            ("", f"The mutable borrow of {owner} ends here.")]
    brief = [("", f"Write to an element of {owner}."), ("", f"The mutable borrow of {owner} ends.")]
    name = owner.lstrip("*")
    last = ([], [])
    if owner.startswith("*") and b.v[t.m.binding.local]["arg"]:
        use = only(b.peers(b.events[q.loan]["at"], "ReferenceLastUse", dict(local=t.m.binding.local, projection=[])))
        if use is not None:
            if b.events[use]["also_defines"] or b.site(use) != b.site(q.loan):
                return
            last = ([("", f"This reborrow is the last direct use of parameter {name}.")],
                    [("", f"Last direct use of {name} for this reborrow.")])
            extra.append(use)
    expected = (
        [(cue, f"Rust borrows {owner} mutably for {q.text}."), *last[0], (cue, ("i" if cue else "I") + rec), *full],
        [(cue, ("m" if cue else "M") + f"utable borrow of {owner} for {q.text}."), *last[1],
         (cue, ("m" if cue else "M") + short), *brief],
    )
    if refs := citations(b, q, points, expected, cue):
        return [n], refs, [*via, *extra]


def distinct_len(b, q, c):
    """A second immutable receiver can supply a different argument."""
    for i in b.kind["Borrow"]:
        loan = b.events[i]
        if i == q.loan or loan["kind"] != "Shared" or loan["place"] != b.events[q.loan]["place"]:
            continue
        move = only(b.users[loan["store"]["local"]])
        get = call(b, move) if move is not None else None
        if (not get or not same_loan(b, loan) or get.args != {1: move} or not get.written
                or get.written[-1] != "method" or get.target() != get.function or get.function != "len"
                or get.written[:2] != c.argument(1)[:2] or not path_to(b, get.result, q.loan)
                or sole(b, get.result) != c.args.get(2)):
            continue
        yield i


def inserted(b, q, target, chain, owner, kind, separate, expected):
    """If the copy shares a mark with its own collection's insert,
    require its distinct reservation and activation and the entire
    ordered hover. The citation below only covers the copy itself.
    """
    from rv3_borrows import mut_required
    from rv3_link_phases import reservation

    c = call(b, chain[0])
    place = b.events[q.loan]["place"]
    if (not c or c.function != "insert" or not c.written or c.written[-1] != "method"
            or c.args.get(3) != chain[0] or not mut_required(b, target.m, place)):
        return
    ph = only(p for i in b.kind["Reservation"] if b.events[i]["place"] == place
              and (p := reservation(b, i)) and p.invoke.result == c.result)
    if (not ph or ph.end is None or not path_to(b, ph.reserve, q.loan)
            or not path_to(b, q.result, ph.activate) or not same_loan(b, b.events[ph.reserve])):
        return
    if kind == "map":
        if len(separate) != 1 or not path_to(b, ph.reserve, separate[0]):
            return
        before = (
            [f"insert reserves a mutable borrow of {owner}.",
             f"Until the call starts, {owner}.len() can read {owner}, but another mutable borrow is blocked (requires mut on {owner}).",
             f"len borrows {owner} immutably.", f"The immutable borrow of {owner} ends when len returns.",
             f"The len result for {owner} goes to the key in insert."],
            [f"insert reserves a mutable borrow of {owner}.",
             f"{owner}.len() can still read {owner} (requires mut on {owner}).",
             f"Immutable borrow of {owner} for len.", f"The immutable borrow of {owner} ends on return from len.",
             f"Transfer of len’s result for {owner} to the key in insert."],
        )
    else:
        before = ([f"The call needs a mutable reference to {owner} (requires mut on {owner})."],
                  [f"The call needs mutable access to {owner} (requires mut on {owner})."])
    after = ([f"insert borrows {owner} mutably.", f"The mutable borrow of {owner} ends when insert returns."],
             [f"Mutable borrow of {owner} for insert.", f"The mutable borrow of {owner} ends on return from insert."])
    if all(seq == [*(("", text) for text in lead), *copy, *(("", text) for text in end)]
           for seq, lead, copy, end in zip(target.words, before, expected, after, strict=True)):
        return [*ph.cuts(), ph.end, *separate]

def copied(b, q, points, via, kind):
    pick = selected(b, q)
    if not pick:
        return
    stage, read, l = pick
    if (not b.scratch(l) or only(b.defs[l]) != stage or not path_to(b, q.result, read)
            or not (receipt := delivery(b, q, stage, l))):
        return
    end = occurrence(b, q, read)
    purpose, chain, sent = receipt
    t, glyph = points
    owner = subject(b, q.loan, t.m)
    if (not owner or end is None or not all(on_site(b, j, m) for m in (t.m, glyph.m)
                                             for j in (read, stage, end, *chain, *sent))):
        return
    separate = ()
    if kind == "map" or purpose.startswith("to update "):
        if kind == "map":
            c = call(b, chain[0])
            if not c or not c.written or c.written[-1] != "method" or c.written[-2] != 3:
                return
            separate = tuple(distinct_len(b, q, c))
        source = "the selected value"
        start = f"index borrows {owner} immutably."
        short = f"mmutable borrow of {owner} for index."
    else:
        source = q.text
        start = f"Rust borrows {owner} immutably for {source}."
        short = f"mmutable borrow of {owner} for {source}."
    cue = only(head for head, body in t.words[0] if body == start)
    if (cue in (None, "On this path, ") or not all(check_path(b, j, m, cue) for m in (t.m, glyph.m)
            for j in (stage, read, end, *chain, *sent))):
        return
    result = ("", "Indexing returns an immutable reference.")
    end_words = ("t" if cue else "T") + f"he immutable borrow of {owner} ends"
    expected = (
        [(cue, start), result, ("", f"Rust copies {source} {purpose}."), (cue, end_words+" here.")],
        [(cue, ("i" if cue else "I") + short), result, ("", f"Copy of {source} {purpose}."), (cue, end_words+".")],
    )
    embedded = purpose.startswith("for argument ") and t.words != list(expected)
    if embedded:
        extra = inserted(b, q, t, chain, owner, kind, separate, expected)
        if not extra:
            return
        chain.extend(extra)
    refs = citations(b, q, points, expected, cue, separate=separate)
    if refs:
        return [q.result, stage, read, *sent], refs, [*via, *chain, end], embedded


def index_results(b):
    # Two independent results can share one dot and glyph on an
    # assignment such as v[2] = v[0]. In that case the immutable
    # copy must account for the entire prefix before the write.
    groups = {}
    for n in b.kind["CallResult"]:
        if (b.rows[n]["rule"] or b.reasons[n] or not (q := subscript(b, n))
                or not (data := reference(b, q)) or not (points := slots(b, q))):
            continue
        via, kind = data
        proof = mutable(b, q, points, via) if q.mutable else copied(b, q, points, via, kind)
        if proof:
            groups.setdefault(points[1].target, []).append((q, *proof, False) if q.mutable else (q, *proof))
    for target, group in groups.items():
        glyph = b.by_target[target]
        if len(group) == 2:
            first, second = sorted(group, key=lambda item: item[0].mutable)
            left, right = first[0], second[0]
            if (first[4] or left.mutable or not right.mutable or right.result not in first[3]
                    or any(a != [0, 4] or z != [4, len(seq) - 4]
                           for a, z, seq in zip(first[2][-1][1:], second[2][-1][1:], glyph.words, strict=True))):
                continue
        elif len(group) == 1:
            _, _, refs, _, embedded = group[0]
            if not embedded and any(span != [0, len(seq)] for seq, span in zip(glyph.words, refs[-1][1:], strict=True)):
                continue
        else:
            continue
        for q, ids, refs, chain, _ in group:
            claims = [i for i in ids if not b.rows[i]["rule"] and not b.reasons[i]]
            reason = ("indexing returns the mutable reference used for the write" if q.mutable
                      else "copy through the returned indexing reference to the stated destination")
            b.record(claims, refs, reason, via=[j for j in dict.fromkeys([*chain, *ids]) if j not in claims])
