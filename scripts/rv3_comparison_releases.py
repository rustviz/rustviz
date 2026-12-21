"""A conditional release distinguishes two string tests. Resolve
the HIR alternatives before looking for either hover. Neither the
outer path nor "eq" alone determines the release being described."""
import re
from rv3_arguments import sole
from rv3_borrows import edge_matches, erased, issued, issue_store
from rv3_calls import call
from rv3_guard_transfers import judge
from rv3_contact import column
from rv3_link_branch_ends import decision
from rv3_link_deref import includes
from rv3_link_literal_comparisons import receiver, tests, comparison
from rv3_link_nested import ordinary
from rv3_observe import Body, only, pointer_targets
from rv3_paths import outcomes, written_row


def context(b, n):
    cases = outcomes(b, b.events[n]["at"][0])
    if not cases:
        # A match nested inside another arm can have two different
        # successful edges to the outer arm. Its enclosing HIR range
        # still fixes the required lane even without a Boolean prefix.
        a,z = b.site(n)["span"]
        arms = sorted(t for t in b.d.hir["leg"] if t[4] == b.owner
                      and t[0] <= a < z <= t[1])
        return "/".join(f"{t[5]}.{t[6]}" for t in arms), ""
    case = only(cases)
    if case is None or case[0] != "bool":
        return
    d = decision(b, *case[2:4])
    if not d or d[0] != case or len(d[1]) != 2:
        return
    origin = d[1][1]
    e = b.events[origin]
    copy = only(b.peers(e["at"], ("Copy",)))
    if copy is None or e["k"] != "Assignment" or e["type"] != "bool":
        return
    p = b.events[copy]["place"]
    name = b.root(p["local"])
    a, z = b.site(origin)["span"]
    if not name or p["projection"] or b.d.source[a:z] != name.encode():
        return
    arm = only(t for t in b.d.hir["leg"] if t[4] == b.owner and t[-1] == "if"
               and t[6] == int(not case[1]) and t[11:13] == (a,z)
               and t[0] <= b.site(n)["span"][0] < b.site(n)["span"][1] <= t[1])
    if arm:
        return f"{arm[5]}.{arm[6]}", f"{name} is {str(case[1]).lower()}"


def pair(b,n):
    p = b.events[n]["place"]
    l = p["local"]
    if (p["projection"] or not b.scratch(l) or not b.v[l]["immutable_ref"]
            or b.v[l]["ty"] != "&str" or only(b.defs[l]) != n):
        return
    c = call(b,n)
    if not c or not (origin := receiver(b,c)) or not (outer := context(b,n)):
        return
    start, *_ = origin
    place = b.events[start]["place"]
    source = place["local"]
    name = b.root(source)
    # receiver() established either String or exactly one dereference
    # of a reference to String or Box<String> for this particular call.
    if name and place["projection"] == ["deref"]:
        name = "*" + name
    uses = sorted(b.users[l],key=lambda i: b.site(i)["span"])
    if not name or len(uses)!=2 or any(b.events[i]["k"]!="Borrow" for i in uses):
        return
    spans = tests(b,c,uses)
    if not spans or len(spans)!=2:
        return
    a,z = spans[0][0],spans[1][1]
    first, second = [b.d.source[j:k].decode() for j,k in spans]
    if first==second or not all(re.fullmatch(r'"[a-zA-Z0-9_]{0,24}"',x) for x in (first,second)):
        return
    left, right = [comparison(b,n,q) for q in uses]
    if not left or not right or left[4] != right[4]:
        return
    switch = b.events[left[3]]["at"]
    other = b.events[uses[1]]["at"]
    call2 = b.events[right[2]]
    if (other[1] or call2["at"] != [other[0],1]
            or ("bool",False,switch[0],other[0],None) not in outcomes(b,other[0])):
        return
    lanes = only(t for t in b.d.hir["leg"] if t[4]==b.owner and t[-1]=="match"
                 and t[6]==0 and t[11:13]==(a,z))
    row = written_row(b,uses[0])
    if not lanes or row != written_row(b,uses[1]):
        return
    def death(at,to):
        return only(j for j in b.kind["LoanEnd"] if b.events[j]["at"]==at
                    and b.events[j]["successor"]==to and edge_matches(b,start,j))
    yes = death(switch,[left[4],0])
    ret = death(call2["at"],call2["successor"])
    if yes is None or ret is None or death(switch,other) is not None:
        return
    lane, cond = outer
    branch = (lane+"/" if lane else "")+f"{lanes[5]}.0"
    verify(b, source, start, yes, ret, left, right, lanes[:2], lane, branch, row, cond, first, second,
           [start, n, uses, left, right, yes, ret])


def both_cuts(b, start, ok, last):
    """Find a distinct region exit at each of the two specified edges."""
    def actual(j):
        e = b.events[j]
        return only(h for h in b.kind["LoanEnd"] if b.events[h]["at"] == e["at"]
                    and b.events[h]["successor"] == e["successor"] and edge_matches(b, start, h))
    left, right = actual(ok), actual(last)
    if left is not None and right is not None and left != right:
        return left, right


def recorded(b, start, ok, last):
    # A reborrow through a shared reference may have no BorrowIndex.
    # The two slots remain distinct. A parent, if stated, needs its
    # own actual two exits and a verified connection to this receiver.
    loan = b.events[start]
    ref = loan["place"]["local"]
    if (loan["loan"] is not None or loan["place"]["projection"] != ["deref"]
            or not b.v[ref]["immutable_ref"] or b.v[ref]["ty"] != "&std::string::String"
            or any(b.rows[j]["rule"] != "C10" for j in (ok, last))):
        return
    direct = only(n for n in b.defs[ref] if b.reaches(n, start) and b.events[n]["place"] == dict(local=ref,projection=[]))
    if direct is None:
        return
    out = b.events[direct]
    if out["op"] == "Ref":
        source = issued(b, direct)
        if source is None or b.events[source]["kind"] != "Shared":
            return
        via = ref
    elif out["k"] == "CallResult":
        # The restriction on a mutable input can extend through use
        # of the call result. Do not infer which referent was returned.
        invoked = call(b, direct)
        if (not invoked or set(invoked.args) != {1} or out["arity"] != 1
                or not out["successor"] or out["successor"] != [loan["at"][0],0]
                or erased(out["type"]) != "&std::string::String"):
            return
        arg = invoked.args[1]
        init = b.definition(arg)
        if init is None or b.events[arg]["k"] != "Move" or b.events[init]["op"] != "Ref":
            return
        adjusted = only(j for j in b.kind["Reservation"] if issue_store(b,j) == init)
        if adjusted is None:
            return
        r = b.events[adjusted]
        if (r["place"]["projection"] != ["deref"] or not b.scratch(r["place"]["local"])
                or r["store"] != b.events[arg]["place"] or r["loan"] is None
                or b.raw["loans"][r["loan"]].get("activate") != out["at"]
                or not b.events[init].get("auto_ref")):
            return
        source = only(n for n in b.kind["Borrow"]
                      if b.events[n]["store"] == dict(local=r["place"]["local"],projection=[])
                      and (i := issue_store(b,n)) is not None and b.reaches(i, adjusted))
        if source is None or b.events[source]["kind"] != "Mut { kind: Default }":
            return
        via = None
    else:
        return
    entry = b.events[source]
    root = entry["place"]["local"]
    if (entry["loan"] is not None and not entry["place"]["projection"]
            and issue_store(b,source) is not None and b.root(root)
            and b.v[root]["ty"] == "std::string::String"
            and (cuts := both_cuts(b,source,ok,last))):
        return source, root, via, cuts


def box_effect(b, source, row, span, style):
    """One of the arms also replaces the Box or borrows its String.
    Check these complete clauses only on the actual operation's row.
    """
    if b.v[source]["ty"] != "std::boxed::Box<std::string::String>":
        return []
    def inside(i):
        a,z = b.site(i)["span"]
        return (span[0] <= a < z <= span[1] and written_row(b,i) == row
                and b.rows[i]["lane"] == "normal")
    place = dict(local=source,projection=[])
    drops = [i for i in b.kind["DropSite"] if inside(i) and b.events[i]["place"] == place]
    borrows = [i for i in b.kind["Reservation"] if inside(i)
               and b.events[i]["place"] == dict(local=source,projection=["deref"])]
    if not drops and not borrows:
        return []
    name = b.root(source)
    if len(drops) == 1 and not borrows:
        drop = b.events[drops[0]]
        runtime = only(x for x in b.raw["runtime"] if x["at"] == drop["at"]
                       and not x["cleanup"] and x["place"] == place and x["glue"] and not x["guard"])
        dst = only(b.peers(drop["normal"],"Assignment",place))
        moved = only(b.peers(drop["normal"],("Move",)))
        if (not runtime or dst is None or moved is None or not drop["replace"]
                or place not in drop["initialized"] or b.events[dst]["op"] != "Use"
                or b.events[moved]["op"] != "Use" or not inside(dst)
                or (origin := b.definition(moved)) is None or not inside(origin)):
            return
        create = b.events[origin]
        if (create["k"] != "CallResult" or create["callee"] != "std::boxed::Box::<T>::new"
                or create["type"] != b.v[source]["ty"] or create["successor"] != [drop["at"][0],0]):
            return
        words = ([f"Rust drops the old value in {name} before replacing it.", f"{name} now holds a Box.",
                  f"{name} receives the result of Box::new."],
                 [f"Old value in {name} dropped.", f"{name} holds a Box.", f"Store the result of Box::new in {name}."])
    elif len(borrows) == 1 and not drops:
        q = borrows[0]
        issue = b.events[q]
        stored = issue_store(b,q)
        if stored is None or issue["loan"] is None:
            return
        arg = only(b.users[issue["store"]["local"]])
        if arg is None or b.definition(arg) != stored or b.events[arg].get("ordinal") != 1:
            return
        use = call(b,arg)
        if (not use or use.args.get(1) != arg or use.block.get("callee") != "std::string::String::push_str"
                or b.raw["loans"][issue["loan"]].get("activate") != b.events[arg]["at"]
                or not inside(use.result) or only(j for j in b.kind["LoanEnd"]
                    if edge_matches(b,q,j) and b.events[j]["at"] == b.events[arg]["at"]
                    and b.events[j]["successor"] == b.events[use.result]["successor"]) is None):
            return
        words = ([f"push_str borrows *{name} mutably.", f"The mutable borrow of *{name} ends when push_str returns."],
                 [f"Mutable borrow of *{name} for push_str.", f"The mutable borrow of *{name} ends on return from push_str."])
    else:
        return
    return [("",s) for s in words[style]]

def release_dots(b, src, row):
    # Resolve through this column's exact source binding. A suffix
    # can distinguish shadowed variables. It must also be in the text.
    for t in b.participants[src]:
        m = t.m
        if (m.role == "dot" and m.endpoints == (m.handle,None) and m.line == m.end == row
                and m.hit and (name := column(b,src,m))):
            yield t, name


def limits(b, start, right, source):
    # A branch limit can occur *after* the loan end, on a particular
    # outcome of the second comparison. The caller's own direct-use
    # boundary is a distinct event on the parameter.
    holder = dict(local=source,projection=[])
    switch = b.events[right[3]]["at"]
    result = b.blocks[switch[0]]
    no = only(k for tag,k in result["switch"] if tag == "0")
    direct = only(j for j in b.peers(switch,"ReferenceBranch",holder)
                  if not b.events[j]["imaginary"] and b.events[j]["successor"] == [no,0]
                  and [no,0] in result["targets"] and no != right[4])
    at = b.events[start]["at"]
    caller = only(j for j in b.peers(at,"CallerBoundary",holder)
                  if b.v[source]["arg"] and not b.events[j]["imaginary"]
                  and b.events[j]["successor"] == [at[0],at[1]+1])
    return direct, caller


def arm_length(b, src, row, span, success):
    """A len call can share a dot with the exits from the preceding tests.
    Follow the successful match to the call. Prove its own loan and cut,
    and the direct-use boundary for a reference receiver, independently.
    """
    outcome = b.blocks[success]
    if (not outcome.get("checked") or not outcome["real"] or outcome["cleanup"]
            or len(outcome["targets"]) != 1 or outcome["targets"][0] not in outcome["checked_targets"]):
        return
    entry, = outcome["targets"]
    block = b.blocks[entry[0]]
    if (entry[1] or not block.get("checked") or not block["real"] or block["cleanup"]
            or block.get("callee") != "std::string::String::len"
            or only(i for i, x in enumerate(b.blocks) if entry in x["targets"]) != success):
        return
    n = only(b.peers(block["end"], "CallResult"))
    c = call(b,n) if n is not None else None
    if (not ordinary(b,c) or set(c.args) != {1} or c.written[-2:] != (1,"method")
            or not block.get("method") or c.target() != "len" or b.events[n]["type"] != "usize"
            or b.events[n]["successor"] not in block["checked_targets"] or written_row(b,n) != row
            or not span[0] <= c.written[0] < c.written[1] <= span[1]):
        return
    passed = c.args[1]
    store = b.definition(passed)
    q = issued(b,store) if store is not None else None
    arg = c.argument(0)
    if (q is None or not arg or not b.events[store].get("auto_ref") or sole(b,store) != passed
            or b.site(q) != b.site(store) or b.site(store)["span"] != list(arg[:2])
            or b.events[q]["kind"] != "Shared" or not includes(b,q,n)):
        return
    ty = b.v[src]["ty"]
    through = ty == "&std::string::String"
    if not through and ty != "std::string::String":
        return
    issue, moved = b.events[q], b.events[passed]
    if (issue["place"] != dict(local=src, projection=["deref"] if through else [])
            or issue["at"] != [entry[0],block["end"][1]-1]
            or moved["place"] != issue["store"] or moved["k"] != "Move" or not moved["move_out"]
            or not moved["copy_type"] or moved["type"] != b.events[store]["type"]
            or erased(moved["type"]) != "&std::string::String"):
        return
    use = only(h for h in b.d.hir["use"] if h[4] == b.owner and h[:2] == arg[:2])
    start, end = b.v[src]["source"]["span"]
    if (not use or use[-1] != b.root(src) or not start <= use[5] < use[6] == end
            or b.d.source[slice(*use[:2])] != use[-1].encode()
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == use[5:7] and h[-1] == use[-1])):
        return
    end = only(j for j in b.kind["LoanEnd"] if edge_matches(b,q,j)
               and b.events[j]["at"] == block["end"] and b.events[j]["successor"] == b.events[n]["successor"])
    if end is None:
        return
    last = only(b.peers(issue["at"], "ReferenceLastUse", dict(local=src,projection=[])))
    if through:
        if (last is None or b.events[last]["also_defines"] or issue["loan"] is not None
                or b.rows[end]["rule"] != "C10"):
            return
    elif issue["loan"] is None or last is not None:
        return
    return q, store, passed, n, end, last


def length_words(label, through, style):
    if through:
        pair = ([f"This is the last direct use of the current reference in {label}.",
                 f"len reborrows *{label} immutably.",
                 f"The immutable reborrow through {label} ends when len returns."],
                [f"Last direct use of the current reference in {label}.",
                 f"Immutable reborrow of *{label} for len.",
                 f"The immutable reborrow through {label} ends on return from len."])
    else:
        pair = ([f"len borrows {label} immutably.",f"The immutable borrow of {label} ends when len returns."],
                [f"Immutable borrow of {label} for len.",f"The immutable borrow of {label} ends on return from len."])
    return [("",text) for text in pair[style]]


def verify(b, source, start, ok, last, left, right, where, lane, branch, row, cond, first, second, proof):
    src, via, cuts = source, None, (ok,last)
    place = b.events[start]["place"]
    parent = recorded(b, start, ok, last)
    if parent:
        origin, src, via, cuts = parent
        proof += [origin, cuts]
    indirect = place["projection"] == ["deref"] and b.v[source]["immutable_ref"]
    direct, caller = limits(b, start, right, source) if indirect else (None,None)
    marks = list(release_dots(b, src, row))
    label = only({name for _,name in marks})
    guards = [direct,caller]
    if not label:
        for style in range(2):
            judge(b,src,style,"string comparison releases",proof,False)
        return
    if parent:
        if via is not None:
            base = f"immutable borrow of {label} created for {b.root(via)}"
        else:
            base = f"mutable borrow of {label}"
    elif indirect:
        base = f"immutable reborrow through {label}"
    else:
        base = f"immutable borrow of {'*' if place['projection'] else ''}{label}"
    head = f"When {cond}, " if cond else ""
    late = "When "+(cond+" and " if cond else "")+first+" does not match, "
    initial = (("the " if head else "The ")+base+f" ends if {first} matches and "
               f"continues to the comparison with {second} otherwise.")
    final = f"the {base} ends when the comparison with {second} returns."
    # A single mark represents the union only when the drawing has
    # no separate branch columns for this alternative.
    joined = (indirect and not parent and not cond and not any(j is not None for j in guards)
              and not any(t.m.lane == branch for t in b.target))
    length = arm_length(b,src,row,where,left[4])
    if length:
        proof += [length]
    for style in range(2):
        def present(leg, words):
            return only(t for t,x in marks if x == label and t.m.lane == leg and t.words[style] == words)
        if joined:
            expected = [("", f"The {base} ends if {first} matches."),
                        ("", f"Otherwise it ends when the comparison with {second} returns.")]
            valid = present(lane, expected)
        else:
            opening = [(head,initial)]
            closing = [(late,final)]
            tail = box_effect(b, src, row, where, style)
            if tail is not None:
                opening += tail
            if length and length[-1] is None:
                opening += length_words(label,False,style)
            if direct is not None:
                words = ("there are no more direct uses" if not style else "no more direct uses")
                closing.append((f"When neither {first} nor {second} matches, ",
                                f"{words} of the current reference in {label}."))
            if caller is not None:
                words = (f"by the end of this reborrow, the function has finished using parameter {label} directly."
                         if not style else f"no further direct use of {label} once this reborrow ends.")
                opening.append((f"When {first} matches, ",words))
                closing.append(("",words[0].upper()+words[1:]))
            valid = tail is not None and present(branch, opening) and present(lane, closing)
            if (length and length[-1] is not None and direct is not None and caller is None
                    and not parent and not cond and indirect and tail == []
                    and not any(t.m.lane == branch for t,_ in marks)):
                # Here the same reference is used on success and has
                # a separate branch boundary after two failures.
                together = opening + closing[:1] + length_words(label,True,style) + closing[1:]
                valid = present(lane, together)
        judge(b,src,style,"string comparison releases",proof+guards,valid)


def inspect(d):
    if not d.hir["or_part"] or b"as_str" not in d.source:
        return
    targets = list(pointer_targets(d))
    for raw in d.bodies.values():
        b = Body(d,raw,targets)
        for n in b.kind["CallResult"]:
            if b.events[n]["callee"]=="std::string::String::as_str":
                pair(b,n)
