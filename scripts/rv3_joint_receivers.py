"""Read a shared call and dot as one ordered observation.

Recover each operand by its reaching assignment. A shared centre,
identical words, or a matching method name alone proves no order.
"""
from rv3_borrows import edge_matches, erased, issue_store, issued
from rv3_calls import call
from rv3_indexing import indexed
from rv3_observe import Body, loc, only, pointer_targets
from rv3_paths import check_path, outcomes, written_row


def group(b, local, row):
    name = b.root(local)
    if not name or not b.v[local]["user"]:
        return
    hits = {}
    for role in ("dot", "call"):
        t = only(t for t in b.lines[row] if t.m.role == role and t.m.line == t.m.end == row
                 and t.m.column == name and t.m.hit and t.m.endpoints == (t.m.handle, None)
                 and t.m.binding and t.m.binding == b.binding(t.m, t.m.handle)
                 and t.m.binding.local == local)
        if not t:
            return
        hits[role] = t
    dot, icon = hits["dot"], hits["call"]
    if dot.m.handle == icon.m.handle and icon.m.lane in ("", dot.m.lane):
        return dot, icon


def onward(b, n):
    src = b.events[n]
    point = src["place"]
    if point["projection"] or not b.scratch(point["local"]):
        return
    m = only(k for k in b.users[point["local"]] if b.events[k]["k"] == "Move")
    if (m is None or b.events[m]["place"] != point or b.definition(m) != n
            or not b.reaches(n, m) or src["successor"] != [b.events[m]["at"][0], 0]):
        return
    c = call(b, m)
    if c and c.args.get(1) == m:
        return c


def receiver(b, n):
    c = call(b, n)
    if not c or set(c.args) != {1} or not c.written or c.written[-1] != "method":
        return
    use = c.args[1]
    init = b.definition(use)
    if init is None or (start := issued(b, init)) is None or not b.reaches(init, use):
        return
    e = b.events[start]
    if (e["kind"] == "Shared" and e["store"] == b.events[use]["place"]
            and b.events[use]["k"] == "Move" and e["at"][0] == b.events[n]["at"][0]):
        return c, start


def outcome(b, branch, stops, row):
    edges = {}
    for j in stops:
        cases = outcomes(b,b.events[j]["at"][0])
        case = only(cases)
        if not case or case[0]!="variant" or case[1] not in ("Continue","Break"):
            return
        disc = b.events[case[4]]
        if (disc["op"]!="Discriminant" or disc["input"]!=b.events[branch]["place"]
                or disc["at"][0]!=case[2] or not b.reaches(branch,case[4])):
            return
        edges[case[1]] = (case,j)
    if set(edges)!={"Continue","Break"}:
        return
    (success,stop),(residual,early) = edges["Continue"],edges["Break"]
    if success[4]!=residual[4] or b.site(early)["line"]!=row:
        return
    last = only(b.peers(b.events[stop]["at"], "ReferenceLastUse"))
    if last is None:
        return
    dst = b.events[last]["place"]
    holder = b.root(dst["local"])
    w = only(b.defs[dst["local"]])
    if (not holder or dst["projection"] or w is None or not b.v[dst["local"]]["user"]
            or b.events[w]["at"][0]!=success[3] or not b.reaches(w,last)):
        return
    sent = only(b.peers(b.events[w]["at"],"Copy"))
    if sent is None or (tmp:=only(b.defs[b.events[sent]["place"]["local"]])) is None:
        return
    if b.events[tmp]["place"]!=b.events[sent]["place"] or not b.reaches(tmp,sent):
        return
    via = only(b.peers(b.events[tmp]["at"],"Copy"))
    if via is None or not b.reaches(branch,via):
        return
    src = b.events[via]["place"]
    if (src["local"]!=b.events[branch]["place"]["local"]
            or src["projection"]!=[{"downcast":0},{"field":0}]
            or not any(v["name"]=="Continue" and v["index"]==0
                       for v in b.events[success[4]]["variants"])):
        return
    return holder, written_row(b,last), [success,residual,via,tmp,sent,w,last]


def verdict(b, pair, style, issue, support, exact, scoped, valid, report):
    # All candidates remain in the inventory. An order across several
    # written rows cannot be demanded of the first row's receiver.
    d = b.d
    dot, icon = pair
    if report is not None:
        report.append(dict(file=d.name, body=b.body, dot=dot.m.id, icon=icon.m.id,
                           test=issue, proof=support, style=style, exact=exact,
                           scoped=scoped, valid=valid,
                           seen=[t.m.words[style] for t in pair]))
    if scoped:
        d.stats[issue] += 1
        if not valid:
            d.flag(dot.m, issue, [b.body, icon.m.id, support], style)


def adjusted(b, n, report):
    v = receiver(b, n)
    if not v:
        return
    c, ref = v
    addr = b.events[ref]["place"]
    if addr["projection"] != ["deref"] or not b.scratch(addr["local"]):
        return
    d = only(b.defs[addr["local"]])
    if (d is None or b.events[d].get("callee") != "std::ops::Deref::deref"
            or not b.reaches(d, ref) or b.events[d]["successor"] != b.events[ref]["at"]):
        return
    source = receiver(b, d)
    if not source or source[0].written != c.written or c.function != c.target():
        return
    i = source[1]
    if b.events[i]["at"][0] != b.events[d]["at"][0] or outcomes(b, b.events[i]["at"][0]):
        return
    row = written_row(b, n)
    place = b.events[i]["place"]
    l = place["local"]
    marks = group(b, l, row)
    if not marks or marks[0].m.lane:
        return
    name = b.root(l)
    future = onward(b, n)
    if not future:
        return
    stops = [j for j in b.kind["LoanEnd"] if edge_matches(b, i, j)]
    support = [i, d, ref, n, future.result, stops]
    extra = None
    one_row = True
    if c.function == "iter" and not place["projection"] and future.written:
        last = onward(b, future.result)
        if (not last or not last.written or not future.block["callee"].startswith("std::iter::")
                or not last.block["callee"].startswith("std::iter::")
                or future.function != "map" or last.function != "collect"
                or not c.written[0] == future.written[0] == last.written[0]
                or not c.written[1] < future.written[1] < last.written[1]
                or not row == written_row(b, future.result) == written_row(b, last.result)
                or len(stops) != 1):
            return
        end = b.events[stops[0]]
        final = b.events[last.result]
        if end["at"] != final["at"] or end["successor"] != final["successor"]:
            return
        action = "iterator transfer before release"
        words = (
            f"iter borrows {name} immutably. The result of iter moves to map. "
            f"The immutable borrow of {name} ends when collect returns.",
            f"Immutable borrow of {name} for iter. Move from iter’s result to map. "
            f"The immutable borrow of {name} ends on return from collect.")
        support.append(last.result)
        one_row = all(m.written[2] == m.written[3] == row for m in (c, future, last))
        # A distinct call-side reborrow is permitted after the owner
        # borrow. Both must precede the transfer and the edge of release.
        extra = (f"iter reborrows *{name} immutably.",
                 f"Immutable reborrow of *{name} for iter.")
    elif (c.function == "first" and place["projection"] == ["deref"] and b.v[l]["immutable_ref"]
          and future.block["callee"] == "std::ops::Try::branch" and len(stops) == 2):
        read = only(j for j in b.kind["ReferenceLastUse"] if b.events[j]["at"] == b.events[i]["at"]
                    and b.events[j]["place"] == dict(local=l,projection=[]))
        if read is None or not any(b.site(j)["line"] == row for j in stops):
            return
        bound = outcome(b,future.result,stops,row)
        if not bound:
            return
        holder, limit, cuts = bound
        action = "method before direct use and outcome"
        words = (f"first borrows *{name} immutably. This is {name}’s last direct use. "
                 f"This reborrow ends here if ? fails. If ? succeeds, it continues through {holder} until L{limit}.",
                 f"Immutable borrow of *{name} for first. Last direct use of {name}. "
                 f"Reborrow ends on ? failure or continues through {holder} until L{limit}.")
        support.extend([read,*cuts])
    else:
        return
    for style, want in enumerate(words):
        a, z = (t.m.words[style] for t in marks)
        exact = a == z == want
        other = extra and want.replace(". ", ". " + extra[style] + " ", 1)
        valid = exact or (other is not None and a == z == other)
        verdict(b, marks, style, action, support, exact, one_row, valid, report)


def forwarded(b, ref, use):
    # The next reborrow can use a slot filled by distinct branches.
    # Require the last definition on each predecessor separately.
    writer = issue_store(b, ref)
    if writer is None:
        return False
    if b.reaches(writer, use):
        return True
    delivery = b.events[ref]["store"]
    dst = tuple(b.events[use]["at"])
    incoming = b.pred.get(dst, ())
    definitions = b.defs[delivery["local"]]
    if dst[1] or len(incoming) < 2 or len(incoming) != len(definitions):
        return False
    found = set()
    for block, pos in incoming:
        j = only(n for n in definitions if b.events[n]["at"][0] == block)
        if j is None or b.events[j]["place"] != delivery:
            return False
        start = b.events[j]["at"][1]
        if start >= pos or issued(b, j) is None:
            return False
        if any(b.events[k]["place"]["local"] == delivery["local"]
               for p in range(start + 1, pos + 1)
               for k in b.at.get(loc((block, p)), ())):
            return False
        found.add(j)
    return writer in found and found == set(definitions)


def after_push(b, pair, start, op, ref, use):
    """A method may finish before a second loan at the same line.
    Require the activation, release, next issue, and both reborrows
    into the visible binding. No competing use can intervene.
    """
    from rv3_borrow_intervals import ended
    from rv3_borrows import mut_required

    dot, icon = pair
    e = b.events[start]
    l = e["place"]["local"]
    row = op[2]
    leg = b.d.legs.get((b.owner, dot.m.lane))
    if (not leg or leg[12] != "match" or leg[2] != leg[3] or leg[2] != row
            or not b.v[l]["needs_drop"] or not mut_required(b, dot.m, e["place"])):
        return
    pred = only(b.pred.get((e["at"][0], 0), ()))
    if not pred:
        return
    n = only(b.peers(pred, "CallResult"))
    c = call(b, n) if n is not None else None
    if (not c or not c.written or c.function != c.target() or c.function != "push"
            or c.block["callee"] != "std::vec::Vec::<T, A>::push"
            or c.written[2] != row or c.written[3] != row
            or not leg[0] <= c.written[0] < c.written[1] <= op[0] < op[1] <= leg[1]
            or b.events[n]["successor"] != [e["at"][0], 0]
            or not c.args.get(1)):
        return
    k = c.args[1]
    prior = b.definition(k)
    if prior is None:
        return
    first = only(i for i in b.peers(b.events[prior]["at"], "Reservation")
                 if issue_store(b,i) == prior and b.events[i]["place"] == e["place"])
    if first is None:
        return
    number = b.events[first]["loan"]
    if number is None or number == e["loan"]:
        return
    on_return = ended(b.d.hir, b.raw, b.raw["loans"][number], b.d.source, row, leg[7])
    if (not on_return or on_return["method"] != c.function
            or loc(pred) != on_return["call"]
            or any(b.events[i]["place"]["local"] == l
                   for p in range(e["at"][1])
                   for i in b.at.get(loc((e["at"][0], p)), ()))):
        return
    dest = b.events[use]["store"]
    holder = b.root(dest["local"])
    last = issue_store(b, use)
    parent = issue_store(b, ref)
    if (not holder or not b.v[dest["local"]]["user"] or dest["projection"] or last is None
            or not b.v[dest["local"]]["immutable_ref"]
            or parent is None or not b.reaches(parent, use)
            or b.events[ref]["at"][0] != b.events[use]["at"][0]):
        return
    # All three receivers have the same later, unique normal end.
    ends = [only(j for j in b.kind["LoanEnd"] if edge_matches(b,i,j))
            for i in (start, ref, use)]
    if any(j is None for j in ends):
        return
    end = b.events[ends[0]]
    if (any(b.events[j]["at"] != end["at"] or b.events[j]["successor"] != end["successor"]
            for j in ends) or written_row(b, ends[0]) <= leg[7]):
        return
    return first, prior, k, n, number, holder, last, ends, leg[7]


def bound_access(b, pair, op, start, ref, use, expr, support):
    data = after_push(b, pair, start, op, ref, use)
    if not data:
        return False
    dot, icon = pair
    first, prior, moved, method, loan, holder, last, ends, limit = data
    support.extend([first, prior, moved, method, last, ends])
    name = dot.m.column
    # Only the permission of the later loan applies on the arm stroke.
    scope = b.body, b.events[start]["place"]["local"], loan, dot.m.lane, op[2], limit
    b.d.following_index[scope] = name
    for style in range(2):
        seq = dot.words[style]
        head = seq[0][0] if seq else ""
        wanted = ([
            (head, f"mutable borrow of {name} for push (requires mut on {name}) until return."),
            (head, f"immutable borrow of {name} for {expr} to supply {holder}."),
        ] if style else [
            (head, f"push borrows {name} mutably (requires mut on {name}) until the call returns."),
            (head, f"Rust borrows {name} immutably for {expr} to supply {holder}."),
        ])
        valid = (bool(head) and seq == wanted == icon.words[style]
                 and all(check_path(b, event, dot.m, head) for event in (first, start)))
        yield style, valid


def argument_access(b,pair,op,start,ref,use,expr,support):
    """A slice can also go through an explicit & and a shared
    reborrow to a formal parameter. Recover all three loan ends."""
    from rv3_results import parameter
    from rv3_arguments import sole
    dot,icon=pair
    store=issue_store(b,use)
    if store is None:
        return
    arg=sole(b,store,{"Move"})
    c=call(b,arg) if arg is not None else None
    if (not c or not c.written or c.written[-1]!="call" or c.written[2]!=c.written[3]
            or c.block.get("method") or not c.target() or c.target()!=c.function
            or c.args!={1:arg} or b.definition(arg)!=store or not c.argument(0)
            or not b.events[arg]["move_out"] or not b.reaches(store,arg)):
        return
    a,z=c.argument(0)[:2]
    name=parameter(c,1)
    param=only(v for v in b.d.bodies.values() if v["name"]==c.block["callee"])
    if (not name or not param or not param["vars"][1]["immutable_ref"]
            or erased(b.events[arg]["type"])!=param["vars"][1]["ty"]
            or not a<op[0]<op[1]==z or b.site(ref)["span"]!=b.site(use)["span"]
            or b.site(use)["span"]!=[a,z] or c.block["arguments"][0]["span"]!=[a,z]
            or not only(x for x in b.d.hir["address"] if x[4]==b.owner and x[:2]==(a,z))):
        return
    result=b.events[c.result]
    ends=[only(i for i in b.peers(result["at"],"LoanEnd",b.events[j]["place"])
               if b.events[i]["successor"]==result["successor"] and edge_matches(b,j,i))
          for j in (start,ref,use)]
    if any(i is None for i in ends) or not result["successor"]:
        return
    support.extend([store,arg,c.result,*ends])
    source=dot.m.column
    for style,seq in enumerate(dot.words):
        want=([f"Immutable borrow of {source} for {expr}.",
               f"Immutable reborrow of {expr} for {name} in {c.function}.",
               f"The immutable borrow of {source} ends on return from {c.function}."] if style else
              [f"Rust borrows {source} immutably for {expr}.",
               f"{name} in {c.function} receives an immutable reborrow of {expr}.",
               f"The immutable borrow of {source} ends when {c.function} returns."])
        ok=(seq==icon.words[style]==[("",s) for s in want]
            and all(check_path(b,j,dot.m,"") for j in (start,ref,use,c.result)))
        yield style,ok


def selected(b, n, report):
    if not (chain := indexed(b,n)):
        return
    c, store, start, op = chain
    loan = b.events[start]
    l = loan["place"]["local"]
    if (loan["place"]["projection"] or loan["loan"] is None or loan["kind"] != "Shared"
            or not b.reaches(store,c.args[1]) or b.events[c.args[1]]["k"] != "Move"
            or not erased(b.events[n]["type"]).startswith("&[")
            or op[2]!=op[3] or b.site(n)["macros"] or b.site(n)["lowering"]):
        return
    name = b.root(l)
    if not name or b.d.source[slice(*op[6:8])]!=name.encode():
        return
    slot = b.events[n]["place"]
    if not b.scratch(slot["local"]) or only(b.defs[slot["local"]])!=n:
        return
    ref = only(b.users[slot["local"]])
    if (ref is None or b.events[ref]["k"]!="Borrow" or not b.reaches(n,ref)
            or b.events[ref]["place"]!=dict(local=slot["local"],projection=["deref"])
            or b.events[ref]["kind"]!="Shared" or not b.scratch(b.events[ref]["store"]["local"])):
        return
    pair = group(b,l,op[2])
    if not pair:
        return
    dot, icon = pair
    expr = b.d.source[slice(*op[:2])].decode()
    if ".." not in expr or len(expr)>24 or any(x.isspace() for x in expr):
        return
    # Recognise a temporary which is itself borrowed on the way to
    # a join. A direct move to another method, copies into an aggregate
    # or independent uses of the result require different receipts.
    delivery = b.events[ref]["store"]
    use = only(b.users[delivery["local"]])
    nested = (use is not None and not delivery["projection"]
              and b.events[use]["k"] == "Borrow"
              and b.events[use]["kind"] == "Shared"
              and b.events[use]["place"] == dict(local=delivery["local"], projection=["deref"])
              and forwarded(b, ref, use))
    path = all((scope := b.d.legs.get((b.owner, lane))) is not None
               and scope[0] <= op[0] < op[1] <= scope[1]
               for lane in filter(None, dot.m.lane.split("/")))
    support = [op[:4], start, store, c.args[1], n, ref, use]
    bound = dict(bound_access(b, pair, op, start, ref, use, expr, support)) if nested else {}
    if nested and not bound:
        bound = dict(argument_access(b,pair,op,start,ref,use,expr,support))
    for style in range(2):
        seq = dot.words[style]
        head = seq[0][0] if seq else ""
        claim = (f"immutable borrow of {name} for {expr}." if style
                 else f"Rust borrows {name} immutably for {expr}.")
        if style and not head:
            claim = "I"+claim[1:]
        want = [(head,claim),("","Indexing returns a temporary reference.")]
        ok = (seq == icon.words[style] == want and check_path(b,start,dot.m,head))
        verdict(b, pair, style, "index borrow and distinct result",
                support, ok, nested, path and bound.get(style, ok), report)


def inspect(d, report=None):
    d.following_index = {}
    if not any(token in d.source for token in (b"iter", b"first", b"..")):
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d,raw,targets)
        for n in b.kind["CallResult"]:
            callee = b.events[n].get("callee","")
            if callee=="std::ops::Index::index":
                selected(b, n, report)
            elif callee in ("core::slice::<impl [T]>::iter","core::slice::<impl [T]>::first"):
                adjusted(b, n, report)
