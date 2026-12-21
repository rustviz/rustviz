"""Prove scope of a mutable capture and normal return of an activated receiver.

The borrow kind alone doesn't distinguish a unique immutable capture from
a mutable capture through a reference. Join raw MIR by the temporary that
feeds the aggregate. Read the field mode separately from rustc's HIR walk.
For receivers use the source extent of the method expression, not the row
of loan issuance, and require a real end on its normal edge.
"""


def loc(pair):
    return "bb%d[%d]" % tuple(pair)


def capture(rows, body, ref, lo, hi):
    start = ref["at"]
    extent = body["sites"][loc(start)]["callsite"]
    hits = [
        (l, h)
        for a, b, l, h in rows["closure"]
        if [a, b] == extent and l < hi and lo < h
    ]
    if not hits or not ref["kind"].startswith("Mut"):
        return None
    holder = ref["store"]
    if holder["projection"]:
        return None
    events = body["events"]
    # A reused destination isn't evidence for the identity of this loan.
    if [
        e["at"]
        for e in events
        if e["k"] in ("Assignment", "CallResult") and e["place"] == holder
    ] != [start]:
        return None
    if not any(
        e["k"] == "Borrow" and e["at"] == start and e["place"] == ref["place"]
        and e["store"] == holder and e["loan"] == ref["loan"] and e["kind"] == ref["kind"]
        for e in events
    ):
        return None
    uses = [e for e in events if e["k"] in ("Move", "Copy") and e["place"] == holder]
    if len(uses) != 1 or uses[0]["k"] != "Move" or uses[0]["op"] != "Aggregate":
        return None
    move = uses[0]
    at = move["at"]
    if at[0] != start[0] or at[1] <= start[1] or body["sites"][loc(at)]["callsite"] != extent:
        return None
    aggregates = [e["aggregate"] for e in events
                  if e["at"] == at and e["k"] == "Assignment" and e.get("aggregate")]
    if len(aggregates) != 1 or aggregates[0]["kind"] != "closure":
        return None
    owner = aggregates[0]["owner"]
    index = move["ordinal"]
    if not 0 <= index < aggregates[0]["arity"]:
        return None
    modes = [mode for a,b,l,h,o,k,mode in rows["upvar"]
             if [a,b] == extent and (l,h) in hits and int(o) == owner and int(k) == index]
    if len(modes) != 1:
        return None
    kind = {"Mutable": "Mutable", "UniqueImmutable": "Unique"}.get(modes[0])
    if kind is None or (kind == "Unique" and "ClosureCapture" not in ref["kind"]):
        return None
    return [ref["loan"], kind]


def ended(rows, body, ref, raw, lo, hi):
    if not ref.get("activate") or lo >= hi:
        return None
    at = ref["activate"]
    block = body["blocks"][at[0]]
    if (not block.get("method") or not block["real"] or block["cleanup"]
            or block["end"] != at or block.get("call_source") != "Normal"):
        return None
    normal = [p for p in block["targets"] if not body["blocks"][p[0]]["cleanup"]]
    if len(normal) != 1:
        return None
    end = normal[0]
    site = body["sites"][loc(at)]
    issue = body["sites"][loc(ref["at"])]
    if site["macros"] or issue["macros"]:
        return None
    methods = [raw[int(q[6]):int(q[7])].decode()
               for q in rows["application"] if q[-1] == "method"
               and list(q[:2]) == site["callsite"] and q[3] == lo
               and q[2] == issue["line"] == site["line"]]
    if len(methods) != 1 or not block.get("callee", "").endswith("::" + methods[0]):
        return None
    args = [e for e in body["events"]
            if e["at"] == at and e["k"] == "Move" and e["op"] == "Call"
            and e["ordinal"] == 1]
    if len(args) != 1 or args[0]["place"] != ref["store"]:
        return None
    origin = [e for e in body["events"] if e["k"] == "Assignment" and e["place"] == ref["store"]]
    if len(origin) != 1 or origin[0]["op"] != "Ref" or origin[0]["at"] != ref["at"]:
        return None
    stages = [e for e in body["events"]
              if e.get("loan") == ref["loan"] and e.get("place") == ref["place"]]
    if not (any(e["k"] == "Reservation" and e["at"] == ref["at"] and e["store"] == ref["store"]
                for e in stages)
            and any(e["k"] == "Activation" and e["at"] == at for e in stages)
            and any(e["k"] == "LoanEnd" and e["at"] == at and e["successor"] == end
                    and not e["imaginary"] for e in stages)):
        return None
    return {"method":methods[0], "call":loc(at), "normal":loc(end)}


def inspect(rows, body, raw, record, lo, hi, stats, flag):
    fact = record["fact"]
    access = fact["access"]
    tag = access if isinstance(access, str) else next(iter(access))
    detail = {} if isinstance(access, str) else access[tag]
    from rv3_reference_fields import inspect_record, inspect_return_record
    inspect_record(body,raw,record,lo,hi,stats,flag)
    inspect_return_record(body,record,hi,stats,flag)
    claimed = record.get("capture_loan")
    done = record.get("completed_method")
    if tag not in ("ExclusiveLoan", "Constraint", "Contact", "CheckedLoan", "Crossing"):
        if claimed or done:
            flag("interval", ["unrelated access", tag])
        return
    p = fact["place"]
    target = record.get("exclusive") or detail.get("target") or p
    refs = [q for q in body["loans"] if q["place"] == target["id"]
            and (tag == "ExclusiveLoan" or q["loan"] == detail.get("loan"))]
    text, brief = record["explain"], record["brief"]
    actual = []
    for ref in refs:
        cap = capture(rows, body, ref, lo, hi)
        if cap:
            actual.append(cap)
    if claimed or actual:
        stats["capture checks"] += 1
        if not claimed or claimed not in actual or not target["id"]["local"] == p["id"]["local"]:
            flag("M2", ["capture identity or extent", claimed, actual, lo, hi])
        else:
            name = target["name"]
            if claimed[1] == "Unique":
                tokens = ("unique access", "unique closure access")
            else:
                tokens = ("mutably", "mutably")
            for txt, token in zip((text,brief), tokens):
                if ("closure" not in txt.lower() or token not in txt.lower() or name not in txt
                        or tag != "ExclusiveLoan" and "outside the closure" not in txt
                        or "can’t" in txt and "outside the closure" not in txt):
                    flag("M2", ["capture qualification", claimed, token, name, txt])
    if tag != "Contact":
        if done:flag("interval", ["wrong return fact", tag])
        return
    result = ended(rows, body, refs[0], raw, lo, hi) if len(refs) == 1 else None
    if done or result:
        stats["returned receivers"] += 1
        if not done or done != result:
            flag("interval", ["wrong method end", done, result, lo, hi])
            return
        ref = refs[0]
        issue = body["sites"][loc(ref["at"])]["line"]
        method = result["method"]
        name = target["name"]
        if (detail["line"] != issue or not detail["mutable"] or ref["place"] != p["id"]
                or record["witness"] not in (f'Point(At({loc(ref["at"])}))',
                                              f'Point(Before({result["call"]}))')
                or f"L{issue}’s {method} has returned, ending its mutable borrow of {name}." not in text
                or f"{method} returned. L{issue}’s mutable borrow of {name} ended." not in brief):
            flag("interval", ["wrong completed restriction", issue, method, name, text, brief])


def capture_name(d, binding, body, ref):
    """Displayable projection proved by the Borrow, including autoderef for a field."""
    b = [e for e in body["events"] if e["k"] == "Borrow" and e["loan"] == ref["loan"]
         and e["at"] == ref["at"] and e["place"] == ref["place"]]
    if len(b) != 1:
        return None
    path = ref["place"]["projection"]
    count = sum(p == "deref" for p in path)
    fields = b[0]["fields"]
    if (path[:count] != ["deref"]*count or len(fields) != len(path)-count
            or any(not isinstance(p,dict) or "field" not in p for p in path[count:])):
        return None
    root = binding.name
    name = root + "".join("." + str(f) for f in fields) if fields else "*"*count + root
    if not path and len([q for q in d.hir["binding"] if q[4] == root]) > 1:
        names = {name, f"{name} from L{binding.line}"}
    else:
        names = {name}
    return name, names, count, fields


def inspect_live(d):
    """Use only the two panels, independently collected hits, MIR and HIR.
    In particular, do not select the anticipated restriction from the audit.
    """
    for m in d.marks:
        if not m.hit or not m.binding or m.role not in ("line", "branch_line") or m.line >= m.end:
            continue
        from rv3_reference_fields import inspect_mark
        inspect_mark(d,m)
        words = " ".join(m.words).lower()
        specific = "outside the closure" in words or "closure access" in words or any(
            s in words for s in ("closure borrows", "closure reborrows", "closure has unique access"))
        final = " has returned, ending its mutable borrow " in words or " returned. l" in words
        b = m.binding
        body = d.bodies[b.body]
        options = [set(),set()]
        closed = [set(),set()]
        for ref in body["loans"]:
            if ref["place"]["local"] != b.local or not ref["kind"].startswith("Mut"):
                continue
            at = body["sites"][loc(ref["at"])]["line"]
            # The call may already have returned before an indexing loan
            # issued on the same line. Its restriction governs this stroke.
            scope = b.body, b.local, ref["loan"], m.lane, m.line, m.end
            if (m.column == b.name and m.role == "branch_line"
                    and getattr(d, "following_index", {}).get(scope) == b.name):
                if m.id.endswith(("/bevel1", "/bevel2")):
                    # Only the connector carries the HIR arm label.
                    leg = d.legs[b.body, m.lane]
                    pattern = d.source[leg[8]:leg[9]].decode()
                    for choices in closed:
                        choices.add(f"This line tracks {b.name} in the {pattern} arm.")
                    continue
                action = f"you can’t move {b.name}, change it or borrow it mutably."
                closed[0].add(f"While the immutable borrow of {b.name} from L{at} lasts, {action}")
                closed[1].add(f"During {b.name}’s immutable borrow from L{at}, {action}")
                continue
            witness = f"L{at}’s" in " ".join(m.words) or f"from L{at}" in " ".join(m.words)
            if not ref["place"]["projection"] and (final or witness):
                r = ended(d.hir, body, ref, d.source, m.line, m.end)
                if r and m.column == b.name:
                    label = r["method"]
                    tail = ("During the call, you couldn’t use it directly.",
                            "While reserved, it prevented moves, assignment and mutable borrowing.",
                            "While reserved, it prevented assignment and mutable borrowing.")
                    for phrase in tail:
                        closed[0].add(f"L{at}’s {label} has returned, ending its mutable borrow of {b.name}. {phrase}")
                    closed[1].add(f"{label} returned. L{at}’s mutable borrow of {b.name} ended.")
            mode = capture(d.hir, body, ref, m.line, m.end)
            if not mode:
                continue
            descriptor = capture_name(d, b, body, ref)
            if descriptor is None:
                continue
            name, names, count, fields = descriptor
            if m.column not in (b.name,name):
                continue
            if not specific and (not witness or "borrow" not in words or fields and m.column != name):
                continue
            for subject in names:
                if mode[1] == "Unique":
                    options[0].add(f"The closure has unique access through {subject}.")
                    options[1].add(f"Unique closure access through {subject}.")
                    long = f"The closure has unique access to {subject} from L{at}. While it does,"
                    short = f"Unique closure access to {subject} from L{at}."
                else:
                    options[0].add(f"The closure borrows {subject} mutably.")
                    options[1].add(f"Closure borrows {subject} mutably.")
                    # Built-in dereference can be through an owned Box.
                    # Its precise capture borrows the pointee. Only a
                    # reference base can supply the stated reborrow.
                    base = body["vars"][b.local]
                    boxed = (count==1 and not fields and not base["ref"]
                             and base["ty"].startswith("std::boxed::Box<")
                             and ref["place"]==dict(local=b.local,projection=["deref"])
                             and mode[1]=="Mutable" and ref["kind"].startswith("Mut {"))
                    verb = "reborrows" if count == 1 and not fields and not boxed else "borrows"
                    long = f"The closure {verb} {subject} mutably on L{at}. During this borrow,"
                    short = f"Closure {verb} {subject} mutably on L{at}."
                if mode[1]=="Mutable" and boxed and m.column==b.name:
                    action = f"use {b.name} as a whole"
                elif count:
                    action = f"use {subject} through " + "*"*(count-1) + b.name
                elif fields and m.column == b.name:
                    action = f"use {b.name} as a whole"
                else:
                    action = f"use {subject} directly"
                options[0].add(f"{long} you can’t {action} outside the closure.")
                options[1].add(f"{short} You can’t {action} outside the closure during this borrow.")
        for group, required, label in ((options,specific,"closure restriction"),(closed,final,"method end")):
            if not group[0] and not required:
                continue
            for style, observed in enumerate(m.words):
                if observed not in group[style]:
                    d.flag(m, label, sorted(group[style]), style)
                else:
                    d.stats["live " + label] += 1
