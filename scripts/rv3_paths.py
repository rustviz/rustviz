"""Execution conditions for captions, reconstructed from normal MIR edges.

No text or lane label establishes that a branch ran. Walk backward from
the event and stop at the tested edge on each path. If entry can bypass
it, or two targets can reach this cut, do not infer a particular outcome.
"""
from bisect import bisect_right
from collections import defaultdict
import re
from rv3_inventory import loc


def backward(b, stop, switch):
    key = (stop, switch)
    if key not in b.forced:
        reached = set()
        seen = set()
        work = [stop]
        while work:
            point = work.pop()
            if point in seen:
                continue
            seen.add(point)
            if not point:
                reached.clear()
                break
            for (pred, _) in b.pred.get((point, 0), ()):
                if pred == switch:
                    reached.add(point)
                else:
                    work.append(pred)
        b.forced[key] = next(iter(reached)) if len(reached) == 1 else None
    return b.forced[key]


def outcomes(b, stop):
    if stop in b.conditions:
        return b.conditions[stop]
    found = []
    for k, data in enumerate(b.blocks):
        if not data.get("switch") or not data["real"] or data["cleanup"] or not data.get("tested"):
            continue
        to = backward(b, stop, k)
        if to is None:
            continue
        case = direct_outcome(b, k, to)
        if case:
            found.append(case)
    b.conditions[stop] = found
    return found


def direct_outcome(b,k,to):
    """Decode one known edge. A statement later in the target
    still needs backward() to establish which edge reached it."""
    data = b.blocks[k]
    if (not data.get("switch") or not data["real"] or data["cleanup"] or not data.get("tested")
            or [to,0] not in data["targets"] or to in data.get("invalid",())
            or b.blocks[to]["cleanup"]):
        return
    disp = dict(data["switch"])
    src = data["tested"]
    tests = [j for j in b.defs[src["local"]] if b.events[j]["place"] == src]
    tested = b.events[tests[0]] if len(tests) == 1 else {}
    if tested.get("op") == "Discriminant" and tested.get("variants"):
        # Include the otherwise case. Several enum discriminants
        # may choose the same target, e.g. in a wildcard arm.
        candidates = [v for v in tested["variants"] if disp.get(v["tag"], data["otherwise"]) == to]
        if len(candidates) == 1:
            return ("variant", candidates[0]["name"], k, to, tests[0])
    elif not src["projection"] and b.v[src["local"]]["ty"] == "bool":
        truth = [i for i in (0, 1) if disp.get(str(i), data["otherwise"]) == to]
        if len(truth) == 1:
            return ("bool", bool(truth[0]), k, to, None)
    else:
        return ("test", None, k, to, None)


def cycle(b, block):
    if block in b.cyclic:
        return b.cyclic[block]
    todo = [block]
    seen = set()
    while todo:
        x = todo.pop()
        if x in seen:
            continue
        seen.add(x)
        for y, _ in b.blocks[x]["targets"]:
            if b.blocks[y]["cleanup"] or y in b.blocks[x].get("invalid", ()):
                continue
            if y == block:
                b.cyclic[block] = True
                return True
            todo.append(y)
    b.cyclic[block] = False
    return False


def spelling(b, k):
    """Use the actual test span, not a neighboring line or identifier."""
    s = b.sites[loc(b.blocks[k]["end"])]
    x, y = s["span"]
    if s["macros"] or not 0 <= x < y <= len(b.d.source):
        return
    return " ".join(b.d.source[x:y].decode().split())


def lowered(b, case, name):
    *_, j = case
    return j is not None and "Desugaring(" + name + ")" in b.site(j)["lowering"]


def loop_result(b, case):
    """Identify the call whose Option this particular switch tested."""
    from rv3_observe import only
    kind,arm,bb,_,j = case
    if kind!="variant" or arm not in ("Some","None") or not lowered(b,case,"ForLoop"):
        return
    test=b.events[j]
    slot=test["input"]
    if (not slot or slot["projection"] or not b.scratch(slot["local"])
            or test["place"]!=b.blocks[bb]["tested"]):
        return
    origin=only(b.defs[slot["local"]])
    if origin is None:
        return
    call=b.events[origin]
    g=b.blocks[call["at"][0]]
    if (call["k"]=="CallResult" and call["place"]==slot and call["at"]==g["end"]
            and g.get("lang")=="IteratorNext" and call["successor"] in g["targets"]
            and "Desugaring(ForLoop)" in b.site(origin)["lowering"]
            and b.reaches(origin,j)):
        return origin


def named_next(b, case):
    """Return the local actually borrowed for the next() feeding this switch."""
    from rv3_observe import only
    from rv3_calls import call as invocation
    from rv3_contact import resolved_use
    kind, arm, bb, _, j = case
    if kind != "variant" or arm not in ("Some", "None") or j is None:
        return
    test = b.events[j]
    slot = test["input"]
    if (not slot or slot["projection"] or not b.scratch(slot["local"])
            or test["place"] != b.blocks[bb]["tested"] or lowered(b, case, "ForLoop")):
        return
    call = only(b.defs[slot["local"]])
    if call is None:
        return
    e = b.events[call]
    block = b.blocks[e["at"][0]]
    if (e["k"] != "CallResult" or e["place"] != slot or e["at"] != block["end"]
            or block.get("lang") != "IteratorNext" or block.get("call_source") != "Normal"
            or e["successor"] not in block["targets"] or b.site(call)["macros"]
            or not b.reaches(call, j)):
        return
    # A named path distinguishes two receivers, not just two switches.
    # Cross-check the lang item with the callee and the written HIR call.
    c = invocation(b, call)
    if (not c or c.result != call or e["callee"] != "std::iter::Iterator::next"
            or e["arity"] != 1 or not block.get("method") or c.target() != "next"
            or c.written[-1] != "method" or not block["real"] or block["cleanup"]
            or not block["checked"] or e["successor"] not in block["checked_targets"]):
        return
    arg = only(n for n in b.peers(e["at"], "Move")
               if b.events[n].get("ordinal") == 1 and b.events[n].get("op") == "Call")
    recv = c.argument(0)
    if (arg is None or c.args.get(1) != arg or not b.events[arg]["move_out"]
            or not recv or list(recv[:2]) != block["arguments"][0]["span"]):
        return
    temp = b.events[arg]["place"]
    if temp["projection"] or not b.scratch(temp["local"]):
        return
    pre = only(b.defs[temp["local"]])
    if (pre is None or b.events[pre].get("op") != "Ref"
            or b.events[pre]["place"] != temp or not b.reaches(pre, arg)):
        return
    loan = only(b.events[n] for n in b.peers(b.events[pre]["at"], ("Borrow", "Reservation"))
                if b.events[n].get("store") == temp and b.events[n].get("kind", "").startswith("Mut"))
    if not loan or loan["place"]["projection"]:
        return
    local = loan["place"]["local"]
    if (b.site(pre) != block["arguments"][0] or b.site(pre)["macros"]
            or not resolved_use(b, local, list(recv[:2]), True)):
        return
    name = b.root(local)
    if name and b.v[local]["user"] and only(i for i in range(len(b.v)) if b.root(i) == name) == local:
        return name, local, call


def next_pair(b, cases, prefix, edge=None):
    equal = re.fullmatch(r"When (\w+)\.next\(\) and then (\w+)\.next\(\) return (Some|None), ", prefix)
    mixed = re.fullmatch(r"When (\w+)\.next\(\) returns (Some|None) after (\w+)\.next\(\) returned (Some|None), ", prefix)
    if equal:
        first, second, a = equal.groups()
        z = a
    elif mixed:
        second, z, first, a = mixed.groups()
    else:
        return False
    if first == second:
        return False
    calls = [(case, found) for case in cases if (found := named_next(b, case))]
    for one, (x, l, i) in calls:
        for two, (y, r, j) in calls:
            if ((x, one[1], y, two[1]) == (first, a, second, z) and l != r and i != j
                    and backward(b, b.events[j]["at"][0], one[2]) == one[3]
                    and joint(b, [one, two], ["matching " + a, "matching " + z], edge=edge)):
                return True
    return False


def nested_iterator(b, case):
    """Display name of a nested for loop. Derive it from final SVG
    numbering, HIR nesting, and the actual Iterator::next destination.
    Do not use the line of the event that follows the loop.
    """
    from rv3_observe import only
    call = loop_result(b, case)
    if call is None or case[1] != "None":
        return
    _, _, k, _, j = case
    sites = (b.site(call), b.site(j), b.sites[loc(b.blocks[k]["end"])])
    loops = [q for q in b.d.hir["cycle"] if q[4] == b.owner]
    loop = only(q for q in loops if all(q[:2] == tuple(s["callsite"]) and
                "Desugaring(ForLoop)" in s["lowering"] for s in sites))
    if not loop or not any(a <= loop[0] < loop[1] <= z and (a,z) != loop[:2]
                           for a,z,*_ in loops):
        return
    line = only(i for i, physical in b.d.physical.items() if physical == loop[2])
    if line and sum(q[2] == loop[2] for q in loops) == 1:
        return f"the loop on L{line}", f"L{line}’s iterator"
    if len(loops) == 2:
        return "the inner loop", "the inner iterator"


def exhaustion_prefix(b, case):
    if case[1] == "None" and loop_result(b, case) is not None:
        name = nested_iterator(b, case)
        return "When " + (name[0] if name else "the loop") + " runs out of items, "


def length_test(b, tested, val, cue):
    """Trace the usize operands to the slice metadata and actual numeral."""
    from rv3_observe import only
    i = only(b.defs[tested["local"]])
    if i is None:
        return False
    op = b.events[i]
    if (op["place"] != tested or op.get("operator") not in ("Eq", "Ge")
            or b.site(i)["macros"] or not b.source(i).strip().startswith("[")):
        return False

    def operand(n, ordinal):
        return only(t for t in b.peers(b.events[n]["at"], ("Copy", "Move"))
                    if b.events[t]["ordinal"] == ordinal)

    def origin(n, ordinal):
        use = operand(n, ordinal)
        if use is None:
            return
        source = b.definition(use)
        if source is not None and b.site(source)["span"] == b.site(i)["span"]:
            return source

    meta = origin(i, 0)
    if meta is not None and b.events[meta]["op"] == "Use":
        meta = origin(meta, 0)
    if meta is None or b.events[meta].get("operator") != "PtrMetadata":
        return False
    length = operand(meta, 0)
    if length is None:
        return False
    access = b.events[length]
    if access["k"] == "Move":
        setup = origin(meta, 0)
        if setup is None or b.events[setup]["op"] != "RawPtr" or not b.events[setup]["input"]:
            return False
        if not re.fullmatch(r"\*(?:const|mut) \[.+\]", b.events[setup]["type"]):
            return False
    elif not re.fullmatch(r"&(?:mut )?\[.+\]", b.v[access["place"]["local"]]["ty"]):
        return False
    right = origin(i, 1)
    if right is None:
        n = op.get("usize")
    elif b.events[right]["op"] == "Use" and b.events[right]["constant"]:
        n = b.events[right].get("usize")
    else:
        return False
    if n is None:
        return False
    prefix = "the L%d slice " % b.site(i)["line"]
    if not cue.startswith(prefix):
        return False
    claim = cue[len(prefix):]
    if op["operator"] == "Ge":
        if n == 1:
            return claim == ("is nonempty" if val else "is empty")
        return claim == (f"has {n}+ elements" if val else f"has fewer than {n} elements")
    if n == 0:
        return claim == ("is empty" if val else "is nonempty")
    return claim == ("has " if val else "doesn’t have exactly ") + str(n) + (" element" if n == 1 else " elements")


def selected_boolean(b, event, cue, case):
    """Resolve a SwitchInt wider than the expression it tests.

    The scrutinee of a boolean match can be a copy of the binding
    itself. The value of a block can instead be the output of its
    final comparison. Require the actual switch operand in either case.
    """
    kind, truth, block, to, _ = case
    if kind != "bool" or direct_outcome(b, block, to) != case:
        return False
    switch = b.blocks[block]
    point = switch["end"]
    place = switch["tested"]
    reads = list(b.peers(point, ("Copy", "Move"), place))
    if len(reads) != 1:
        return False
    read, = reads
    operand = b.events[read]
    source = b.site(read)
    if (operand["op"] != "SwitchInt" or operand["ordinal"] != 0 or operand["type"] != "bool"
            or place["projection"] or source["macros"] or source["callsite"] != source["span"]):
        return False
    a, z = source["span"]
    hir = b.d.hir
    local = place["local"]
    if operand["k"] == "Copy":
        # The match-arm rule already reads direct uses of a local
        # reference. Only use the special receiver proof for the
        # reservation itself or for a reborrow at a caller boundary.
        e = b.events[event]
        if (e["k"] == "ReferenceLastUse"
                and (not b.v[e["place"]["local"]]["arg"]
                     or len(list(b.peers(e["at"], "CallerBoundary", e["place"]))) != 1)):
            return False
        from rv3_link_consumed import match_arm
        if list(match_arm(b, event, local=True)) != [(f"When {cue}, ", read)]:
            return False
        slots = b.v[local].get("names", ())
        if (len(slots) != 1 or slots[0]["place"] != place or b.v[local]["guard_ref"]
                or not any(leg[4] == b.owner and leg[7] == a and z < leg[8] and leg[-1] == "match"
                           for leg in hir["leg"])):
            return False
        item = slots[0]
        at = item["source"]
        key = b.body, *at["span"]
        if at["macros"] or at["span"] != at["callsite"] or len(b.d.equivalent[key]) != 1:
            return False
        binding, = b.d.equivalent[key]
        if (binding.name != item["name"] or binding.local != local
                or cue != f"{binding.name} is {str(truth).lower()}"):
            return False
        uses = [u for u in hir["use"] if u[4] == b.owner and a <= u[0] < u[1] <= z]
        return (len(uses) == 1 and uses[0][5:7] == tuple(at["span"])
                and str(uses[0][-1]) == binding.name and uses[0][1] == z
                and b.d.source[slice(*uses[0][:2])].decode() == binding.name)
    from rv3_lexical_ends import block_test
    if not truth or not b.scratch(local) or block_test(b, case) != cue:
        return False
    writer = b.definition(read)
    if writer is None:
        return False
    op = b.events[writer]
    site = b.site(writer)
    x, y = site["span"]
    if (op["k"] != "Assignment" or op["op"] != "Operator" or op["place"] != place
            or op["type"] != "bool" or op["at"][0] != block or op["at"][1] >= point[1]
            or site["macros"] or site["callsite"] != site["span"] or not a < x < y < z
            or not any(tail[:2] == (x, y) for tail in hir["tail"])):
        return False
    comparisons = [q for q in hir["operation"] if q[4] == b.owner and q[:2] == (x, y)
                   and q[-1] == "binary"]
    if len(comparisons) != 1:
        return False
    expr, = comparisons
    operators = {"Gt": ">", "Ge": ">=", "Lt": "<", "Le": "<=", "Eq": "==", "Ne": "!="}
    sign = operators.get(op.get("operator"))
    if (not sign or x != expr[6] or y != expr[11]
            or b.d.source[expr[7]:expr[10]].decode().strip() != sign):
        return False
    if (op["usize"] is None or str(op["usize"]) != b.d.source[expr[10]:y].decode()
            or not any(lit[4] == b.owner and lit[:2] == expr[10:12] for lit in hir["literal"])):
        return False
    inputs = list(b.peers(op["at"], ("Copy", "Move")))
    if len(inputs) != 1:
        return False
    left, = inputs
    read = b.events[left]
    result = b.definition(left)
    if read["type"] != "usize" or read["ordinal"] != 0 or result is None:
        return False
    from rv3_calls import call
    invoked = call(b, result)
    return (invoked is not None and invoked.result == result and invoked.written is not None
            and invoked.written[:2] == expr[6:8] and invoked.target() == invoked.function
            and b.events[result]["successor"] == [block, 0])


def receiver_test(b, event, m, terms, cases):
    """Check the selection on the reservation or the direct use it ends.

    Keep this local to the receiver. In particular, a match can also
    guard aggregate construction or passing a value to another call,
    each with its own checks on the binding and the tested operand.
    """
    e = b.events[event]
    if (m.role not in ("dot", "call") or e["k"] not in ("Reservation", "ReferenceLastUse")
            or len(terms) not in (1, 2)):
        return False
    reservations = [j for j in b.peers(e["at"], "Reservation")
                    if b.events[j]["place"]["local"] == e["place"]["local"]]
    if len(reservations) != 1:
        return False
    j, = reservations
    loan = b.events[j]
    if loan["loan"] is None or loan["kind"] != "Mut { kind: TwoPhaseBorrow }":
        return False
    for case in cases:
        if not selected_boolean(b, event, terms[-1], case):
            continue
        if len(terms) == 1:
            return True
        if any(first[0] == "variant" and fits(b, terms[0], first)
               and backward(b, case[2], first[2]) == first[3] for first in cases):
            return True
    return False


def qualified_condition(b, case, expr):
    """For a quoted path call, require the actual bool result and edge.

    Spelling alone cannot connect a call to a particular branch. Leave
    unrelated expressions (e.g. comparisons) to their own checks.
    """
    if "::" not in expr or not re.fullmatch(r"[\w:]+\([\w.()]*\)", expr):
        return True
    from rv3_passes import predicate
    return predicate(b, case, expr)


def equality_operator(b, info, result):
    """An explicit == lowered to the comparison trait, distinct from a string pattern."""
    if (info.get("call_source")!="OverloadedOperator" or len(info.get("arguments",()))!=2
            or b.site(result)["macros"] or b.site(result)["lowering"]):
        return False
    left,right=info["arguments"]
    if any(q["span"]!=q["callsite"] or q["macros"] or q["lowering"] for q in (left,right)):
        return False
    # Use both HIR children and both argument locations of this same
    # typed call. No nearby source comparison suffices.
    return sum(h[4]==b.owner and h[-1]=="binary" and list(h[:2])==b.site(result)["span"]
               and list(h[6:8])==left["span"] and list(h[10:12])==right["span"]
               and b.d.source[h[7]:h[10]].strip()==b"=="
               for h in b.d.hir["operation"])==1


def fits(b, cue, case):
    kind, val, k, to, j = case
    if kind == "variant":
        if lowered(b, case, "QuestionMark"):
            return cue in (("? succeeds", "the earlier ? succeeds") if val == "Continue"
                           else ("? fails", "? takes the early exit"))
        if lowered(b, case, "ForLoop"):
            if val == "None" and (nested := nested_iterator(b, case)):
                return cue in (nested[0] + " runs out of items", nested[1] + " ends")
            return cue in (("an item arrives", "the iterator yields an item") if val == "Some" else
                           ("the loop runs out of items", "the iterator ends", "no item arrives"))
        if cue in ("matching " + val, "Rust matches " + val):
            return True
        src = b.events[j]["input"]
        return not src["projection"] and b.root(src["local"]) and cue == b.root(src["local"]) + " is " + val
    if kind == "test":
        switch = b.blocks[k]
        labels = {str(v) for v, bb in switch["switch"] if to == bb}
        if to == switch["otherwise"] and not labels and len(switch["switch"]) == 1:
            n = switch["switch"][0][0]
            src = switch["tested"]
            return (not src["projection"] and b.root(src["local"]) and
                    re.fullmatch(r"[iu](?:size|8|16|32|64|128)", b.v[src["local"]]["ty"]) and
                    cue == b.root(src["local"]) + " != " + str(n))
        if to != switch["otherwise"] and len(labels) == 1:
            value = next(iter(labels))
            src = switch["tested"]
            return (cue == value + " matches" or
                    not src["projection"] and b.root(src["local"]) and
                    cue == b.root(src["local"]) + " == " + value)
    if kind != "bool":
        return False
    if cue.startswith("the captured "):
        from rv3_closure_moves import tested as captured_test
        name = captured_test(b, k)
        return bool(name and cue == f"the captured {name} is {str(val).lower()}")
    expr = spelling(b, k)
    if not expr or not qualified_condition(b, case, expr):
        return False
    if cue == f"{expr} returns {str(val).lower()}":
        from rv3_passes import predicate
        return predicate(b, case, expr)
    if val and cue == expr and re.fullmatch(r"[\w.]+\([\w.]*\)",expr):
        from rv3_passes import lazy, predicate
        extent = tuple(b.sites[loc(b.blocks[k]["end"])]["span"])
        if any(extent in (left,right) for leg in b.d.hir["leg"]
               if leg[4]==b.owner and leg[-1]=="if" for left,right,_ in lazy(b,leg[11:13])):
            return predicate(b,case,expr)
    if val and cue == expr:
        return True
    if cue in (expr + " is " + str(val).lower(), "(" + expr + ") is " + str(val).lower()):
        return True
    tested = b.blocks[k]["tested"]
    if cue == f"({expr}) evaluates to {str(val).lower()}":
        test = b.blocks[k]["end"]
        loads = [q for q in b.defs[tested["local"]] if b.events[q]["place"] == tested]
        if len(loads) != 1 or tested["projection"]:
            return False
        op = b.events[loads[0]]
        return (op["at"] == [k,test[1]-1] and op["op"] == "Operator"
                and op["operator"] in ("Ge","Gt","Le","Lt","Eq","Ne")
                and b.site(loads[0])["span"] == b.sites[loc(test)]["span"])
    if re.match(r"the L\d+ slice ", cue):
        return length_test(b, tested, val, cue)
    ops = [b.events[q] for q in b.defs[tested["local"]] if b.events[q]["place"] == tested]
    if len(ops) != 1:
        return False
    if ops[0]["op"]=="Call" and cue=="the comparison is "+str(val).lower():
        # For a string pattern use rustc's MatchCmp. An explicit
        # comparison also needs the exact HIR operands of ==.
        # Both consume the boolean returned on this normal edge.
        switch=b.blocks[k]
        users=[i for i in b.peers(switch["end"],"Move",tested)
               if b.events[i]["op"]=="SwitchInt" and b.events[i]["ordinal"]==0]
        j=b.definition(users[0]) if len(users)==1 else None
        info=b.blocks[ops[0]["at"][0]]
        return (j is not None and b.events[j]==ops[0]
                and ops[0]["k"]=="CallResult" and ops[0]["type"]=="bool"
                and ops[0]["successor"]==switch["end"]==[k,0]
                and (info.get("call_source")=="MatchCmp" or equality_operator(b,info,j))
                and info["end"]==ops[0]["at"]
                and info["callee"]==ops[0]["callee"]=="std::cmp::PartialEq::eq"
                and b.site(j)["span"]==b.site(users[0])["span"])
    if ops[0]["op"] == "Use" and ops[0]["constant"] and type(ops[0].get("bool")) is bool:
        # The switch has both edges even for a literal condition. Check
        # the literal at its own definition and the condition against
        # the forced edge. The cue describes that edge, not a prediction
        # about the value the expression evaluates to.
        use = [i for i in b.peers(b.blocks[k]["end"], "Move", tested)
               if b.events[i]["op"]=="SwitchInt" and b.events[i]["ordinal"]==0]
        writer=b.definition(use[0]) if len(use)==1 else None
        if (writer is not None and b.events[writer]==ops[0]
                and b.site(writer)["span"]==b.site(use[0])["span"]==b.sites[loc(b.blocks[k]["end"])]["span"]
                and expr==str(ops[0]["bool"]).lower()
                and cue=="the Boolean constant tests "+str(val).lower()):
            return True
    if ops[0]["op"] == "Operator" and ops[0].get("operator") in ("Eq", "Ne", "Lt", "Le", "Gt", "Ge"):
        if not expr.startswith("[") and cue == "the comparison is " + str(val).lower():
            return True
        # For an ordered inverse, independently check integer operands.
        # A floating-point comparison could also have failed on NaN.
        opposite = {"Lt": ("<", ">="), "Le": ("<=", ">"),
                    "Gt": (">", "<="), "Ge": (">=", "<")}
        op = ops[0].get("operator")
        if not val and op in opposite:
            s, t = opposite[op]
            pieces = re.fullmatch(r"(\w+) " + s + r" ([0-9]+)", expr)
            if pieces and cue == f"{pieces[1]} {t} {pieces[2]}":
                operands = [b.events[n] for n in b.peers(ops[0]["at"], ("Move", "Copy"))]
                if (len(operands) == 1 and operands[0].get("ordinal") == 0 and
                        re.fullmatch(r"[iu](?:size|8|16|32|64|128)", operands[0]["type"])):
                    return True
        if not val and ops[0].get("operator") in ("Eq", "Ne"):
            x, y = (" == ", " != ") if ops[0]["operator"] == "Eq" else (" != ", " == ")
            if expr.count(x) == 1 and expr.replace(x, y) == cue:
                return True
    return False


def joint(b, cases, terms, used=(), edge=None):
    if not terms:
        return edge is None or (used and used[-1][2:4]==edge)
    for case in cases:
        if case in used or not fits(b, terms[0], case):
            continue
        # For an ordered chain, the previous selection must have
        # reached the next test. Two lookalike tests cannot be one.
        if used and backward(b, case[2], used[-1][2]) != used[-1][3]:
            continue
        if joint(b, cases, terms[1:], (*used, case), edge):
            return True
    return False


def guard_text(b, k):
    x, y = b.sites[loc(b.blocks[k]["end"])]["span"]
    for a, z, _, _, owner, _, _, left, right, _, _ in b.d.hir["guard"]:
        if owner == b.body and a == x and z == y:
            src = b.d.source
            head = src[left:right].decode() + " if " + src[a:z].decode()
            return " ".join(head.split())


def fallback_after_guard(b, event, m, cases):
    """Real successor of the failed guard, excluding the imaginary edge."""
    e = b.events[event]
    bb = e["at"][0]
    block = b.blocks[bb]
    if (m.lane or e.get("imaginary") is not False or block["end"] != e["at"]
            or block["targets"] != [e.get("successor")]):
        return False
    target = b.sites[loc(e["successor"])]
    if target["macros"] or b.site(event)["macros"]:
        return False
    i, j = b.site(event)["span"]
    for kind, value, k, to, _ in cases:
        if kind!="bool" or value or to!=bb:
            continue
        test = b.sites[loc(b.blocks[k]["end"])]
        for a,z,_,_,o,match,arm,p,q,*_ in b.d.hir["guard"]:
            if (o!=b.owner or test["macros"] or [a,z]!=test["span"] or not p<=i<j<=q):
                continue
            leg = b.d.legs.get((o,f"{match}.{arm+1}"))
            if (leg and leg[12]=="match" and list(leg[:2])==target["span"]
                    and b.d.source[leg[8]:leg[9]]==b"_"
                    and not any(s[4:7]==(o,match,arm+1) for s in b.d.hir["guard"])):
                return True
    return False


def source_arm(b, event, m, cases, label, *, edge=None, departure=None):
    return bool(arm_scope(b,event,m,cases,label,edge=edge,departure=departure))


def arm_scope(b, event, m, cases, label, *, edge=None, departure=None):
    """Resolve complete patterns, including payloads, on a selected arm.

    A raw enum name alone cannot tell apart arms binding x and y. Require
    actual rustc source positions inside the chosen arm. Match on the
    owner's HIR ids, not by proximity to the mark.
    """
    owner = b.owner
    guarded = {(x, i) for *_, o, x, i, _, _, _, _ in b.d.hir["guard"] if o == owner}
    candidates = set()
    if not any(o == owner and r[12] == "match" for (o, _), r in b.d.legs.items()):
        return False
    arcs = {(k,to) for _, _, k, to, _ in cases}
    at = b.events[event]["at"][0]
    # A single wildcard can receive several enum discriminants. This
    # proves an arm selection only, never a particular variant.
    if edge is None:
        for k, data in enumerate(b.blocks):
            if (not data.get("switch") or not data["real"] or data["cleanup"]
                    or not data.get("tested") or any(i==k for i,_ in arcs)):
                continue
            to = backward(b, at, k)
            if to is None:
                continue
            v = data["tested"]
            defs = [b.events[j] for j in b.defs[v["local"]] if b.events[j]["place"] == v]
            if len(defs)!=1 or defs[0].get("op")!="Discriminant":
                continue
            disp = dict(data["switch"])
            if sum(disp.get(x["tag"],data["otherwise"])==to for x in defs[0].get("variants") or ()) > 1:
                arcs.add((k,to))
    for k, to in arcs:
        split = b.sites[loc(b.blocks[k]["end"])]
        x, y = split["span"]
        if split["macros"] or split["lowering"] or x == y:
            continue
        for (o, leg), scope in b.d.legs.items():
            if owner != o or scope[12] != "match" or tuple(map(int, leg.split("."))) in guarded:
                continue
            a, z, _, _, start, end, _, _, p, q, *_ = scope
            if not start <= x < y <= p < q <= end:
                continue
            # Test positions in an outer guard must never label an inner arm.
            if any(other == owner and parent[12] == "match" and
                   parent[4:6] == scope[4:6] and parent[8] < y
                   for (other, _), parent in b.d.legs.items()):
                continue
            if m.lane and any(v.startswith(leg.split(".")[0]+".") and v != leg
                              for v in m.lane.split("/")):
                continue
            if departure and not a <= departure.span[0] < departure.span[1] <= z:
                continue
            for where in (b.sites[loc((to, 0))], b.site(event)):
                i, j = where["span"]
                if not where["macros"] and (a <= i < j <= z or p <= i < j <= q):
                    candidates.add((start, end, leg, b.d.source[p:q].decode()))
    # Select structurally, before comparing text. An outer match or a
    # completed match earlier in the function cannot label an inner arm.
    i, j = departure.span if departure else b.site(event)["span"]
    enclosing = [c for c in candidates if c[0] <= i < j <= c[1]]
    if enclosing:
        candidates = {c for c in enclosing if not any(
            c[0] < d[0] and d[1] <= c[1] for d in enclosing)}
    if len(candidates)!=1:
        return False
    _,_,leg,text=next(iter(candidates))
    if text!=label:
        return False
    return b.d.legs[owner,leg]


def arm_occurrence(b,event,m,departure):
    # On a return dot, the same outer Drop may execute from several
    # returns. Only a verified origin at this row relocates it.
    if departure and m.line==departure.line:
        from rv3_departures import routes
        if departure in routes(b.d,b.raw).origins(b.events[event]["at"]):
            return departure.span
    return b.site(event)["callsite"]


def local_choice(b,event,m,cases,tag,departure,edge):
    """A variant can stand for a longer binding pattern. Prove both
    the discriminant and the location, even for an if-let binding."""
    term=tag+" matches" if tag.isdecimal() else "matching "+tag
    for case in cases:
        if not fits(b,term,case):
            continue
        k,to=case[2:4]
        split=b.sites[loc(b.blocks[k]["end"])]
        x,y=split["span"]
        if split["macros"] or split["lowering"] or x==y:
            continue
        a,z=(b.sites[loc((to,0))]["callsite"] if edge is not None
             else arm_occurrence(b,event,m,departure))
        for (owner,leg),scope in b.d.legs.items():
            if owner!=b.owner or any(
                part.partition(".")[0]==leg.partition(".")[0] and part!=leg
                for part in m.lane.split("/")):
                continue
            l,r,_,_,start,end,_,_,p,q,_,_,kind=scope
            if kind=="match":
                if (start<=x<y<=p<q<=end and (l<=a<z<=r or p<=a<z<=q)
                        and not any(o==owner and t[12]=="match" and t[4:6]==(start,end)
                                    and t[8]<y for (o,_),t in b.d.legs.items())):
                    return True
            elif kind in ("if","else") and any(
                    t[4]==owner and p<=t[0]<t[1]<=q and t[6]<=x<y<=t[7]
                    and (l<=a<z<=r or kind=="if" and t[6]<=a<z<=t[7])
                    for t in b.d.hir["test"]):
                return True
    return False


def macro_fallback_edge(b, event, m, cases, edge):
    """At a switch edge entering an expansion, match its external
    callsite to the entire arm. Require every explicit scalar pattern
    to have a separate edge and the final wildcard to have its own."""
    e=b.events[event]
    k=e["at"][0]
    switch=b.blocks[k]
    target=b.sites.get(loc((edge,0)))
    if (m.line!=m.end or not m.hit or m.role not in ("dot","call")
            or m.endpoints!=(m.handle,None) or not m.binding or m.binding.body!=b.body
            or m.binding.local!=e["place"]["local"] or m.column!=m.binding.name
            or e["k"]!="ReferenceBranch" or e["imaginary"] or e["successor"]!=[edge,0]
            or not target or not target["macros"] or target["lowering"]
            or not switch.get("checked") or e["at"]!=switch["end"]
            or switch.get("otherwise")!=edge or switch["checked_targets"]!=switch["targets"]
            or not any(v[:4]==("test",None,k,edge) for v in cases)):
        return False
    values=switch["switch"]
    if len({edge,*(v for _,v in values)})!=len(values)+1:
        return False
    site=b.site(event)
    if site["macros"] or site["lowering"]:
        return False
    x,y=site["span"]
    arms=[r for r in b.d.hir["leg"] if r[4]==b.owner and r[-1]=="match" and r[7]==x]
    wildcard=[r for r in arms if b.d.source[r[11]:r[12]]==b"_"]
    if len(wildcard)!=1 or len(arms)!=len(values)+1:
        return False
    arm=wildcard[0]
    if (arm[:2]!=tuple(target["callsite"]) or any(g[4:6]==arm[4:6] for g in b.d.hir["guard"])
            or m.lane and f"{arm[5]}.{arm[6]}" not in m.lane.split("/")):
        return False
    expected={s:v for s,v in values}
    for r in arms:
        if r[4:6]!=arm[4:6] or not x<y<=r[11]<r[12]<=r[8]:
            return False
        if r==arm:
            continue
        dest=expected.pop(b.d.source[r[11]:r[12]].decode(),None)
        if dest is None or r[6]>=arm[6]:
            return False
        case=b.sites.get(loc((dest,0)))
        if not case or case["macros"] or tuple(case["span"])!=r[11:13]:
            return False
    return not expected


def shared_break_end(b, event):
    """Partition histories by the last assignment in a written break.

    Both must write the same slot and account for *all* paths to the
    scope end. A backedge cannot enter this proof as a third exit.
    """
    if b.events[event]["k"] != "ScopeEnd" or b.site(event)["macros"]:
        return False
    a, z = b.site(event)["span"]
    if z != a + 1 or b.d.source[a:z] != b"}":
        return False
    loops = [q[5] for q in b.d.hir["cycle"] if q[4] == b.owner and q[1] == z]
    if len(loops) != 1:
        return False
    exits = [(x, y) for x, y, _, _, o, _, target, kind in b.d.hir["jump"]
             if o == b.owner and target == loops[0] and kind == "break"]
    if len(exits) != 2:
        return False
    work = [tuple(b.events[event]["at"])]
    seen = set()
    values = set()
    reached = set()
    while work:
        bb, n = work.pop()
        if (bb, n) in seen or not (bb or n):
            return False
        seen.add((bb, n))
        if not n:
            before = b.pred.get((bb, n), ())
            if not before:
                return False
            work.extend((k, t+1) for k, t in before)
            continue
        q = bb, n - 1
        sites = list(b.peers(q, ("Assignment", "CallResult")))
        if not sites:
            work.append(q)
            continue
        if len(sites) != 1:
            return False
        i, = sites
        l, h = b.site(i)["callsite"]
        value = b.events[i]["place"]
        if value["projection"] or b.site(i)["macros"]:
            return False
        values.add(value["local"])
        matches = [j for j, (x, y) in enumerate(exits) if x < l < h <= y]
        if len(matches) != 1:
            return False
        reached.add(matches[0])
        if n > b.blocks[bb]["end"][1] + 1:
            return False
    return len(values) == 1 and reached == {0, 1}


def scope_headings(m):
    """Keep return locations and condition labels on the same scope
    across both styles. Do not depend on sentence order or length."""
    from rv3_observe import statement
    from rv3_words import clauses
    subject = re.escape(m.column)
    ending = re.compile(subject + r" (?:goes out of scope|leaves scope)( on return at L\d+)?\.")
    for words in m.words:
        yield sorted((p, q[1] or "") for p, text in map(statement, clauses(words))
                     if (q := ending.fullmatch(text)))


def scope_context(m):
    """Check for one shared heading before a plain storage-end clause.
    Nothing in the following sentence can qualify a preceding end."""
    from rv3_observe import statement
    from rv3_words import clauses
    headings = []
    for words in m.words:
        before = []
        for prefix, text in map(statement, clauses(words)):
            if prefix:
                before.append(prefix)
            if text in (m.column+" goes out of scope.", m.column+" leaves scope."):
                if prefix or len(before) != 1:
                    return None
                headings.append(before[0])
    if len(headings) == 2 and headings[0] == headings[1]:
        return headings[0]


def paired_drop_context(b, event, m):
    """A single ? can either replace a value or drop it on return.

    A guarded drop on one of these dots can follow an earlier transfer
    under its heading. Require both styles to give the same heading
    before this actual drop. A later condition cannot qualify it.
    """
    e = b.events[event]
    if e["place"]["projection"] or not any(
        b.events[j].get("guard") for j in b.peers(e["at"], "RuntimeDrop")
    ):
        return None
    from rv3_departures import routes
    from rv3_observe import statement
    from rv3_words import clauses
    from rv3_question_paths import decode
    from rv3_observe import only
    rt = routes(b.d, b.raw)
    peers = [j for j in b.users[e["place"]["local"]]
             if b.events[j]["k"] == "DropSite" and b.events[j]["place"] == e["place"]]
    updates = [j for j in peers if b.events[j]["replace"] and written_row(b, j) == m.line]
    exits = [(j, d) for j in peers if not b.events[j]["replace"]
             for d in rt.origins(b.events[j]["at"]) if d and d.residual and d.line == m.line]
    if not updates or not exits:
        return None
    if len(updates) != 1 or len(exits) != 1:
        return False
    (exit_site, departure), = exits
    update, = updates
    if event not in (update, exit_site):
        return False

    def leg(i):
        return only(t for case in outcomes(b, b.events[i]["at"][0])
                    if (t := decode(b, case)) and t.span == departure.span)

    ok, early = leg(update), leg(exit_site)
    if (not ok or not early or not ok.success or early.success or ok.call != early.call
            or ok.split != early.split or ok.leg == early.leg):
        return False
    failed = only(k for k, v in rt.lowered.items() if v[7:9] == departure.span
                  and v[-2:] == ("question", "Break"))
    if not failed or (failed in m.lane.split("/")) != (event == exit_site):
        return False
    patterns = (r"Rust checks a drop flag and drops " + re.escape(m.column)
                + r" only if (?:it still holds a value|initialized)\.",
                re.escape(m.column) + r" dropped if initialized\.")
    selected = []
    for words, pattern in zip(m.words, patterns, strict=True):
        labels, found = [], []
        for prefix, text in map(statement, clauses(words)):
            if prefix:
                labels.append(prefix)
            if re.fullmatch(pattern, text):
                if len(labels) != 1 or "?" not in labels[0]:
                    return False
                found.append(labels[0])
        if len(found) != 1:
            return False
        selected.append(found[0])
    return selected[0] if selected[0] == selected[1] else False


def inner_branch(b, cases, yes):
    """Match the full condition of a nested if, with its polarity.
    An outcome while evaluating only the left operand does not suffice."""
    legs = [a for a in b.d.hir["leg"] if a[4] == b.owner]
    for kind, result, k, _, _ in cases:
        if kind != "bool":
            continue
        x, y = b.sites[loc(b.blocks[k]["end"])]["span"]
        for arm in legs:
            if arm[-1] != ("if" if yes else "else"):
                continue
            a, z = arm[11:13]
            if not a <= x < y <= z:
                continue
            before, after = b.d.source[a:x].strip(), b.d.source[y:z].strip()
            if after or before not in (b"", b"!") or (result != bool(before)) != yes:
                continue
            if any(other[5] != arm[5] and other[0] <= arm[7] < arm[8] <= other[1]
                   for other in legs):
                return True
    return False


def check_path(b, event, m, prefix, departure=None, *, edge=None):
    """Read a path prefix against a concrete occurrence."""
    if not b.d.on_branch(m):
        return False
    # The viewer may route a word on a dot through the neighboring
    # call. Check the column and its symbol on either carrier.
    if m.role in ("dot", "call") and (m.column != b.d.columns.get(m.handle)
                                     or m.endpoints != (m.handle, None)):
        return False
    e = b.events[event]
    bb = e["at"][0]
    if e["k"] == "DropSite" and m.role == "dot":
        shared = paired_drop_context(b, event, m)
        if shared is False or (shared and prefix and prefix != shared):
            return False
        if shared:
            prefix = shared
    if e["k"] == "ScopeEnd" and m.role == "dot":
        long, short = scope_headings(m)
        if long != short:
            return False
        if (not prefix and departure and departure.residual
                and ("", "") in long and any(i != event and b.events[i]["k"] == "ScopeEnd"
                                             for i in b.users[e["place"]["local"]])):
            # The row contains both successful evaluation and the
            # early exit. The conditional drop or loan end on the
            # same dot can supply the heading for a following end.
            shared = scope_context(m)
            if (m.line != departure.line or not shared or "?" not in shared
                    or not check_path(b, event, m, shared, departure, edge=edge)):
                return False
    if not prefix:
        return True
    if prefix.startswith("With the "):
        from rv3_or_choices import agrees
        return edge is None and agrees(b, event, prefix)
    if prefix.endswith(" reassignment, "):
        from rv3_overwrites import step
        return step(b,event,m,prefix)
    if prefix == "On either break, ":
        return shared_break_end(b, event)
    jump = re.fullmatch(r"On the (break|continue) at L(\d+), (.*)", prefix)
    if jump:
        from rv3_jump_ends import departure_line
        if edge is not None or not departure_line(b, event, jump[1], int(jump[2])):
            return False
        if not jump[3]:
            return True
        prefix = jump[3][0].upper()+jump[3][1:]
    if departure:
        bb = departure.write[0]
    leaving = re.fullmatch(
        r"(On (?:the |early )?return at |When \? returns early on )"
        r"(L\d+(?:, L\d+)*(?:,? (?:or|and) L\d+)?), (.*)", prefix)
    if leaving:
        if (not departure or leaving[1].startswith("When ?") and not departure.residual
                or departure.line not in {b.d.physical.get(int(n), int(n))
                                          for n in re.findall(r"L(\d+)", leaving[2])}):
            return False
        if not leaving[3]:
            return True
        prefix = leaving[3][0].upper() + leaving[3][1:]
    cases = outcomes(b, bb if edge is None else edge)
    if edge is not None and not any(k == bb and to == edge for _,_,k,to,_ in cases):
        return False
    def chain(selected, terms):
        return joint(b,selected,terms,edge=(bb,edge) if edge is not None else None)
    here = cases if edge is None else [v for v in cases if v[2:4]==(bb,edge)]
    if prefix=="When the first Some matches but a later test fails, ":
        from rv3_lexical_ends import failed_chain
        return departure is None and edge is None and failed_chain(b,event) is not None
    both_false = re.fullmatch(r"When (\w+) matches but (\w+) and (.+) are false, ",prefix)
    if both_false:
        return chain(cases,["matching "+both_false[1],both_false[2]+" is false",
                            both_false[3]+" returns false"])
    if " or " in prefix and prefix.endswith((" returns false, "," returns true, ")):
        from rv3_jump_ends import disjunction
        pair = re.fullmatch(r"When (.+) or (.+), ",prefix)
        return bool(pair and edge is None and departure is None
                    and e["k"] in ("ScopeEnd","DropSite")
                    and disjunction(b,event,pair.groups()))
    if "evaluates to" in prefix or prefix.endswith((" returns false, "," returns true, ")):
        from rv3_short_circuit import condition_call, result, located
        test=result.fullmatch(prefix)
        for case in here:
            if case[0]!="bool":
                continue
            if test:
                span=tuple(b.sites[loc(b.blocks[case[2]]["end"])]["span"])
                sites=[t for t in b.d.hir["operation"] if t[4]==b.body and t[-1]=="binary"]
                if (located(b,test[1],sites,span,test[2])
                        and fits(b,f"({test[1]}) evaluates to {test[3]}",case)):
                    return True
            elif condition_call(b,case,prefix):
                return True
        return False
    if "?" in prefix:
        from rv3_question_paths import local, success, failure, tested, early, returned, decode
        if early.fullmatch(prefix):
            return bool(departure and departure.residual and any(
                (t:=decode(b,c)) and t.span==departure.span and returned(b,t,prefix) for c in here))
        if local.fullmatch(prefix):
            return tested(b, prefix, here, bb, edge)
        if success.fullmatch(prefix) or failure.fullmatch(prefix):
            if prefix == "After two ? operations succeed, " and not chain(cases, ["? succeeds", "? succeeds"]):
                return False
            return tested(b, prefix, here, bb, edge)
    if prefix == "If this assert! fails, " and edge is not None:
        # The switch is on the written condition. Require its actual
        # failing edge to rustc's own built-in assertion reporter.
        from rv3_inventory import failure_edge
        return (b.blocks[edge].get("failure_macro") == "assert_macro"
                and any(k == bb and to == edge and kind == "bool" and val is False
                        for kind, val, k, to, _ in here)
                and bool(failure_edge(b, bb, edge)))
    if prefix == "On this path, ":
        if e["k"]=="DropSite" and m.role=="dot":
            # A vague heading in one style cannot stand in for the
            # actual test printed on the other. A separate exit dot
            # can still identify a fallthrough in both readings.
            from rv3_observe import statement
            from rv3_words import clauses
            long,short=(sorted(p for p,_ in map(statement,clauses(words)) if p)
                        for words in m.words)
            if long!=short:
                return False
        # A generic qualifier at a common brace does not select
        # a return. In particular a failed initializer can bypass
        # the very setting of the local whose drop is cited there.
        if departure:
            if m.line != departure.line:
                return False
            from rv3_departures import routes
            rt = routes(b.d, b.raw)
            # A reference endpoint can instead be the edge *into*
            # this exact return assignment. Looking back from the
            # switch would find the value before the assignment.
            if e["k"] == "ReferenceBranch":
                at = tuple(e["at"])
                to = tuple(e["successor"])
                return (to == departure.write and rt.sources.get(to) == departure
                        and b.pred.get(to) == {at}
                        and any(case[2:4] == (at[0],to[0]) for case in cases))
            if {k for k in rt.origins(e["at"]) if k and k.line == m.line} != {departure}:
                return False
        return bool(cases)
    loops = [v for v in cases if lowered(b, v, "ForLoop")]
    if prefix == "If the loop gets an item, ":
        return any(v[1] == "Some" and loop_result(b, v) is not None for v in loops)
    if prefix == "On each pass, ":
        return cycle(b, bb) or any(v[1] == "Some" for v in loops)
    if prefix == "After the loop, ":
        return any(v[1] == "None" and not nested_iterator(b,v) for v in loops) or (
            not cycle(b, bb) and any(cycle(b, k) for _, _, k, *_ in here))
    exiting = re.fullmatch(r"After the loop ends on (\w+), ", prefix)
    if exiting:
        for kind, val, k, to, disc in here:
            if kind != "variant" or val != exiting[1] or cycle(b, to) or not cycle(b, k):
                continue
            x, y = b.sites[loc(b.blocks[k]["end"])]["span"]
            if any(a <= x < y <= z and m.line == last
                   for a, z, _, _, _, _, _, last in b.d.hir["while_pattern"]):
                return True
            if e["k"]=="DropSite" and departure is None and edge is None:
                from rv3_overwrites import cursor_drop
                if cursor_drop(b,event,m,k,to,disc):
                    return True
        return False
    if prefix == "When one ? succeeds and the next fails, ":
        return chain(cases, ["? succeeds", "? fails"])
    if prefix in ("On each pass where two ? operations succeed, ",
                  "On each pass where one ? succeeds and another fails, "):
        final = "? fails" if "fails" in prefix else "? succeeds"
        return chain(cases, ["an item arrives", "? succeeds", final])
    repeated = re.fullmatch(r"When (.+) tests (false|true) then (true|false), ", prefix)
    if repeated:
        expr, first, second = repeated.groups()
        return first != second and chain(cases, [expr+" is "+v for v in (first, second)])
    if prefix == "In the else-if branch, ":
        from rv3_else_if import second_success
        return second_success(b, cases, here)
    if prefix in ("In the inner if branch, ", "In the inner else branch, "):
        return inner_branch(b, here, "else" not in prefix)
    if prefix in ("In the else branch, ", "In the else arm, ", "In the then arm, ", "In the if arm, "):
        return any(kind == "bool" and val == ("else" not in prefix) for kind, val, *_ in here)
    branch = re.fullmatch(r"In the if (.+) branch, ", prefix)
    if branch:
        for case in here:
            kind, val, k, to, _ = case
            if (kind != "bool" or not val or spelling(b, k) != branch[1]
                    or not qualified_condition(b, case, branch[1])):
                continue
            span = tuple(b.sites[loc(b.blocks[k]["end"])]["span"])
            for (owner, part), leg in b.d.legs.items():
                if owner != b.owner or leg[12] != "if" or leg[8:10] != span:
                    continue
                if not m.lane or not any(v.partition(".")[0] == part.partition(".")[0] and v != part
                                         for v in m.lane.split("/")):
                    return True
        return False
    chosen = re.fullmatch(r"When the (.+) arm runs, ", prefix)
    if chosen:
        # A drop on an outer closing brace may have several nested
        # arm choices. Use the explicit return already proved above.
        return source_arm(b, event, m, here, chosen[1], edge=edge,
                          departure=departure if leaving else None)
    written = re.fullmatch(r"In the (.+) arm, ", prefix)
    if written and edge is None and fallback_after_guard(b,event,m,here):
        # A preceding discriminant is not the arm after a failed guard.
        return written[1]=="_"
    if written:
        where=departure if leaving else None
        if scope:=arm_scope(b,event,m,here,written[1],edge=edge,departure=where):
            # A unique predecessor may still lead beyond the closing
            # brace. The occurrence itself must occupy the selected arm.
            if edge is not None:
                return True
            a,z=arm_occurrence(b,event,m,departure)
            return scope[0]<=a<z<=scope[1] or scope[8]<=a<z<=scope[9]
    if written and written[1]=="_" and edge is not None and macro_fallback_edge(b,event,m,here,edge):
        return True
    tag = re.fullmatch(r"In the (\w+) arm, ", prefix)
    if tag and tag[1]=="_" and m.lane and edge is None:
        leg = b.d.legs.get((b.owner,m.lane.split("/")[-1]))
        a,z = b.site(event)["callsite"]
        return (leg and leg[12]=="match" and leg[0]<=a<z<=leg[1]
                and b.d.source[leg[8]:leg[9]]==b"_" and bool(here))
    if tag:
        return local_choice(b,event,m,here,tag[1],departure,edge)
    guarded = re.fullmatch(r"In the (.+ if .+) arm, ", prefix)
    if guarded:
        return any(kind == "bool" and val and guard_text(b, k) == guarded[1]
                   for kind, val, k, *_ in here)
    tag = re.fullmatch(r"For values other than (\d+), ", prefix)
    if tag:
        return any(kind == "test" and b.blocks[k]["otherwise"] == to
                   and [v for v, z in b.blocks[k]["switch"] if z != to] == [tag[1]]
                   for kind, _, k, to, _ in here)
    if ".next()" in prefix and next_pair(b, cases, prefix, (bb, edge) if edge is not None else None):
        return True
    tag = re.fullmatch(r"When both tests match (\w+), ", prefix)
    if tag:
        return chain(cases, ["matching " + tag[1]] * 2)
    tag = re.fullmatch(r"When matching (\w+) then (\w+), ", prefix)
    if tag:
        return chain(cases, ["matching " + tag[1], "matching " + tag[2]])
    if prefix=="When this iterator yields an item after another ends, ":
        # A preceding loop may have yielded any number of times.
        # Its final None must precede the second call's Some edge.
        for first in loops:
            call=loop_result(b,first)
            if first[1]!="None" or call is None:
                continue
            for second in loops:
                other=loop_result(b,second)
                if (second[1]=="Some" and other is not None and call!=other
                        and backward(b,b.events[other]["at"][0],first[2])==first[3]
                        and chain([first,second],["the iterator ends","an item arrives"])):
                    return True
        return False
    pair = {
        "After both iterators run out, ": ["the iterator ends", "the iterator ends"],
        "When both loops get items, ": ["an item arrives", "an item arrives"],
        "When one iterator ends and another yields an item, ": ["the iterator ends", "an item arrives"],
        "When one iterator yields an item and another ends, ": ["an item arrives", "the iterator ends"],
    }.get(prefix)
    if pair:
        return chain(loops, pair)
    sequential = re.fullmatch(r"When the loop on L(\d+) (gets an item|runs out of items), ",prefix)
    if sequential:
        from rv3_passes import numbered
        match = numbered(b,bb if edge is None else edge,loops,int(sequential[1]),
                         sequential[2]=="gets an item")
        if match is not None:
            return match
        if sequential[2] == "runs out of items" and edge is None and departure is None:
            from rv3_previous_loop import earlier_label
            from rv3_observe import only
            preceding = only(earlier_label(b, event, m))
            if preceding is not None:
                return preceding == int(sequential[1])
    distinct = re.fullmatch(r"On each pass where (\w+) starts at neither (\d+) nor (\d+), ",prefix)
    if distinct:
        from rv3_passes import different
        return different(b,bb if edge is None else edge,cases,*distinct.groups(),
                         site=b.site(event) if edge is None and not departure else None)
    each = re.fullmatch(r"On each pass where (.*), ", prefix)
    if each:
        # The last pass can exit the loop. Look for the cycle through
        # the actual switch even when the operation cannot run again.
        repeated = []
        for case in cases:
            k = case[2]
            a, z = b.sites[loc(b.blocks[k]["end"])]["span"]
            if cycle(b, k) and any(x <= a < z <= y for x, y, *_ in b.d.hir["loop"]):
                repeated.append(case)
        return chain(repeated, each[1].split(" and ")) or (
            (cycle(b, bb) or any(v[1] == "Some" for v in loops)) and
            chain(cases, each[1].split(" and ")))
    branch = re.fullmatch(r"When (.+), ", prefix)
    if branch:
        choices = branch[1].split(" or ")
        if len(choices) == 2 and e["k"] in ("ScopeEnd", "DropSite") and edge is None:
            from rv3_jump_ends import disjunction
            return disjunction(b,event,choices)
        terms = branch[1].split(" and ")
        if terms[0] == "iteration ends":
            terms[0] = "the iterator ends"
        return chain(cases, terms) or (
            edge is None and not departure and receiver_test(b, event, m, terms, cases))
    return False


def written_row(b, n):
    site = b.site(n)
    if site["lowering"] and not site["macros"]:
        a, z = site["span"]
        x, y = site["callsite"]
        if x <= a < z <= y:
            return bisect_right(b.d.offs, a)
    return site["line"]


def paired_epilogues(b, m):
    """Find two different whole drops, exactly one with an actual flag.

    A nested switch can feed the same epilogue from two sides. Recover
    the single enclosing test for each destructor from rustc's normal
    graph. The flag must also select this exact place in elaborated MIR.
    """
    from rv3_destruction import single_runtime, verify_retained
    from rv3_observe import only
    from rv3_scope_exits import both

    if (not m.binding or m.binding.body != b.body or m.lane or m.role != "dot"
            or m.endpoints != (m.handle, None) or m.line != m.end or not b.d.on_branch(m)):
        return
    local = m.binding.local
    name = b.root(local)
    place = dict(local=local, projection=[])
    if name != m.column or not b.v[local]["needs_drop"]:
        return
    sites = [i for i in b.users[local] if b.events[i]["k"] == "DropSite"
             and b.rows[i]["lane"] == "normal" and b.events[i]["place"] == place
             and not b.events[i]["replace"]]
    if len(sites) != 2 or any(written_row(b, i) != m.line for i in sites):
        return
    switch = both(b, sites)
    if switch is None:
        return
    expr = spelling(b, switch)
    seen = {}
    graph = {block["bb"]: block for block in b.raw["runtime_graph"]}
    for i in sites:
        event = b.events[i]
        case = only(outcomes(b, event["at"][0]))
        if not case or case[0] != "bool" or case[2] != switch:
            return
        condition = f"{expr} is {str(case[1]).lower()}"
        if not fits(b, condition, case):
            return
        run = only(b.peers(event["at"], "RuntimeDrop", place))
        if run is None:
            return
        drop = b.events[run]
        conditional = bool(drop.get("guard"))
        if conditional:
            if (place not in event["absent"] or place not in event["initialized"]
                    or drop["variant_gate"] or verify_retained(b, event, drop, graph) != place):
                return
        elif single_runtime(b, i) != run:
            return
        end = only(b.peers(event["normal"], "ScopeEnd", place))
        if end is not None and (written_row(b, end) != m.line
                                or outcomes(b, event["normal"][0]) != [case]):
            return
        seen[conditional] = (f"When {condition}, ", end, i, run)
    if len(seen) == 2:
        return name, seen[False], seen[True]


def return_receipt(b, end, m):
    """A separate return dot can already carry the guarded StorageDead.

    Require a single source return accounting for every arrival at the
    end, both visible readings there and the very same declaration.
    """
    from rv3_departures import routes
    from rv3_link_exits import subject
    from rv3_observe import only
    exits = routes(b.d, b.raw).origins(b.events[end]["at"])
    if not exits or any(not item or item.residual for item in exits):
        return False
    row = only({item.line for item in exits})
    if row is None or row == m.line:
        return False
    for t in b.participants[m.binding.local]:
        if (t.m.line != row or t.m.binding != m.binding or not t.m.hit
                or subject(b, end, t.m) != m.column):
            continue
        long, short = scope_headings(t.m)
        if long != short or len(long) != 1:
            continue
        prefix, suffix = long[0]
        if (not suffix and prefix.startswith("On the return at ")
                and all(check_path(b, end, t.m, prefix, item) for item in exits)):
            return True
    return False


def inspect_epilogues(d):
    """Check both visible labels, including the separate storage end.

    An earlier heading on a single mark is safe only for its own path.
    Search both styles so damage in one cannot hide the other.
    """
    from rv3_observe import Body, pointer_targets

    def paired(m):
        return any(("drop flag" in text or "dropped if initialized" in text)
                   and "goes out of scope." in text and "dropped." in text for text in m.words)

    if not any(paired(m) for m in d.marks):
        return
    targets = list(pointer_targets(d))
    bodies = {}
    for target in targets:
        m = target.m
        if not paired(m) or m.role != "dot":
            continue
        owner = m.binding and m.binding.body
        if owner not in d.bodies:
            d.flag(m, "unbound guarded exit", "no unique compiler binding")
            continue
        if owner not in bodies:
            bodies[owner] = Body(d, d.bodies[owner], targets)
        evidence = paired_epilogues(bodies[owner], m)
        if not evidence:
            continue
        name, direct, guarded = evidence
        for style, seq in enumerate(target.words):
            expected = [(direct[0], name + " goes out of scope."),
                        ("", "Resource dropped." if style else "Its resource is dropped."),
                        (guarded[0], name + " dropped if initialized." if style else
                         f"Rust checks a drop flag and drops {name} only if it still holds a value.")]
            if guarded[1] is not None and not return_receipt(bodies[owner], guarded[1], m):
                expected.append((guarded[0], name + (" leaves scope." if style else " goes out of scope.")))
            if seq != expected:
                d.flag(m, "guarded exit paths", [direct, guarded, expected], style)
            else:
                d.stats["guarded exit paths"] += 1
