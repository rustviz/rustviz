"""Read failures and successes of an arm guard from the two printed clauses.

Use the RefForGuard assignment to identify the arm. A borrow of some
other place on the same row cannot assign an outcome to the binding.
"""
from rv3_inventory import loc
from rv3_observe import Body, only, statement
from rv3_paths import direct_outcome, written_row
from rv3_scope_exits import forced
from rv3_words import clauses


def switches(b, extent):
    k = only(k for k, bb in enumerate(b.blocks)
             if bb.get("switch") and bb["real"] and not bb["cleanup"]
             and tuple(b.sites[loc(bb["end"])]["span"]) == extent)
    if k is None:
        return
    switch = b.blocks[k]
    op = b.sites[loc(switch["end"])]
    if op["macros"] or op["callsite"] != op["span"] or len(switch["targets"]) != 2:
        return
    edges = {}
    for dest, pos in switch["targets"]:
        trial = direct_outcome(b, k, dest)
        if pos or not trial or trial[0] != "bool":
            return
        edges[trial[1]] = dest
    if len(edges) == 2:
        return k, edges


def attempt(b, l):
    from rv3_guard_positions import identity
    place = dict(local=l, projection=[])
    if not b.v[l]["immutable_ref"] or b.v[l]["needs_drop"]:
        return
    choices = []
    for n in b.kind["Assignment"]:
        if (b.v[b.events[n]["place"]["local"]]["guard_ref"]
                and (info := identity(b, n)) and b.events[info[0]]["place"] == place
                and info[3] == b.root(l)):
            choices.append(info)
    one = only(choices)
    if not one:
        return
    issue, _, guard, name = one
    operator = only(op for op in b.d.hir["operation"]
                    if op[-1] == "binary" and op[:5] == guard[:5])
    if not operator or guard[2] != guard[3]:
        return
    token = b.d.source[operator[7]:operator[10]].strip()
    if token not in (b"&&", b"||"):
        return
    first = switches(b, operator[6:8])
    last = switches(b, operator[10:12])
    if not first or not last or first[0] == last[0]:
        return
    a, left = first
    z, right = last
    rhs_if = token == b"&&"
    if (not forced(b, b.events[issue]["at"][0], a)
            or not forced(b, left[rhs_if], z)):
        return
    ends = [i for i in b.users[l] if b.events[i]["k"] == "ScopeEnd"
            and b.rows[i]["lane"] == "normal"]
    if len(ends) != 2 or any(b.events[i]["place"] != place or b.site(i).get("ends_slot") != l
                             for i in ends):
        return
    result = {}
    for passed, dest in right.items():
        i = only(j for j in ends if forced(b, dest, b.events[j]["at"][0]))
        if i is None:
            return
        result[passed] = i
    short = result[not rhs_if]
    if (result[True] == result[False] or not forced(b, left[not rhs_if], b.events[short]["at"][0])
            or b.site(result[True])["span"] != b.site(result[False])["span"]):
        return
    line = only(k for k,v in b.d.physical.items() if v==guard[2])
    if not line:
        return
    return result, line, name, first, last, rhs_if


def third_exit(b, proof):
    """After an accepted guard, a Boolean argument selects an early
    return or the ordinary arm end. Both must retire this very binding.
    Reject any unaccounted intermediate fork, end or cycle."""
    from rv3_paths import backward
    if len(proof.ends) != 3:
        return
    k, j = proof.entry
    block = b.blocks[k]
    if (not block.get("switch") or j >= block["end"][1] or
            any(where == k for where, _ in proof.ends)):
        return
    name = input_name(b, k)
    failure = only(set(proof.failures.values()))
    if not name or failure is None:
        return
    finish = {}
    for entry, _ in block["targets"]:
        branch = direct_outcome(b, k, entry)
        if not branch or branch[0] != "bool" or branch[1] in finish:
            return
        seen = set()
        point = (entry, 0)
        while point not in proof.ends:
            if point in seen:
                return
            seen.add(point)
            bb, pos = point
            current = b.blocks[bb]
            if current["cleanup"] or not current["real"]:
                return
            if pos < current["end"][1]:
                point = bb, pos + 1
            else:
                point = only((dst, at) for dst, at in current["targets"]
                             if not b.blocks[dst]["cleanup"] and b.blocks[dst]["real"])
            if point is None:
                return
        if backward(b, point[0], k) != entry:
            return
        finish[branch[1]] = proof.ends[point]
    if set(finish) != {False, True} or len({failure, *finish.values()}) != 3:
        return
    from rv3_departures import routes
    paths = routes(b.d, b.raw)
    early = only(paths.origins(b.events[finish[True]]["at"]))
    if (not early or early.residual or b.site(failure)["span"] != b.site(finish[False])["span"]
            or any(any(paths.origins(b.events[r]["at"])) for r in (failure,finish[False]))):
        return
    return {False:failure, True:finish[False]}, proof.row, proof.name, name


def pair(b, m):
    from rv3_departures import routes
    key = m.binding
    if (not key or key.body != b.owner or key.name != m.column or m.role != "dot"
            or m.endpoints != (m.handle, None) or b.d.columns.get(m.handle) != m.column
            or b.binding(m, m.handle) != key):
        return
    if not b.v[key.local]["ref"]:
        from rv3_guard_axes import retirement
        return retirement(b, m)
    receipt = attempt(b, key.local)
    passed = "If the guard succeeds, "
    if not receipt:
        from rv3_short_guard import trial, scope_pair
        receipt = only(result for n in b.kind["GuardView"] if (info := trial(b, n))
                       and b.events[info.view]["place"]["local"] == key.local
                       and (result := scope_pair(b, info)))
        if not receipt:
            receipt = only(result for n in b.kind["GuardView"]
                           if (info := trial(b, n, single_input=True))
                           and b.events[info.view]["place"]["local"] == key.local
                           and (result := scope_pair(b, info)))
        if not receipt:
            receipt = only(result for n in b.kind["GuardView"] if (info := trial(b, n))
                           and b.events[info.view]["place"]["local"] == key.local
                           and (result := third_exit(b, info)))
            if receipt:
                passed = f"If the guard succeeds and {receipt[3]} is false, "
    if not receipt:
        if not b.v[key.local]["immutable_ref"]:
            from rv3_guard_axes import retirement
            return retirement(b, m)
        return
    ends, row, name, *_ = receipt
    arm = routes(b.d, b.d.bodies[b.owner])
    if (b.d.physical[row] >= m.line or name != m.column or m.line != m.end
            or any(written_row(b, i) != m.line or not arm.lane(m, b.site(i)["span"])
                   for i in ends.values())):
        return
    readings = {}
    for style, verb in enumerate(("goes out of scope", "leaves scope")):
        visible = list(map(statement, clauses(m.words[style])))
        required = [(f"If the guard fails on L{row}, ", f"{name} {verb} then."),
                    (passed, f"{name} {verb} here.")]
        if sorted(visible) != sorted(required):
            return
        readings[style] = dict(zip((ends[False], ends[True]), required))
    if ([p for p, _ in map(statement, clauses(m.words[0]))]
            != [p for p, _ in map(statement, clauses(m.words[1]))]):
        return
    return readings


def read_clause(s, m, drawing):
    if not m.binding:
        return
    b = Body(drawing, drawing.bodies[m.binding.body], [])
    if m.role == "branch_line":
        from rv3_guard_axes import retirement
        results = retirement(b, m)
    else:
        results = pair(b, m)
    if results and any(s == prefix + clause for claims in results.values()
                       for prefix, clause in claims.values()):
        return "scope"


def input_name(b, block):
    # Follow the actual switch operand to the copy of a bool argument.
    # HIR must resolve the operand use to this exact argument. Do not
    # reconstruct the test from spelling or search an enclosing row.
    bb = b.blocks[block]
    slot = bb["tested"]
    k, j = bb["end"]
    if not j or slot["projection"] or b.v[slot["local"]]["ty"] != "bool":
        return
    used = only(b.peers(bb["end"], "Move", slot))
    put = only(b.peers([k,j-1], "Assignment", slot))
    copy = only(b.peers([k,j-1], "Copy"))
    if (used is None or put is None or copy is None
            or b.events[used]["op"] != "SwitchInt" or b.defs[slot["local"]] != [put]
            or b.events[put]["op"] != "Use" or b.events[copy]["op"] != "Use"
            or b.events[copy]["type"] != "bool" or b.site(used)["span"] != b.site(copy)["span"]):
        return
    argument = b.events[copy]["place"]
    l = argument["local"]
    v = b.v[l]
    name = b.root(l)
    if not name or argument["projection"] or not v["arg"] or v["ty"] != "bool":
        return
    if sum(r["name"]==name for var in b.v for r in var.get("names",())) != 1:
        return
    start, stop = v["source"]["span"]
    ref = only(u for u in b.d.hir["use"] if u[4]==b.owner and u[5:7]==(start,stop)
               and u[-1]==name and list(u[:2])==b.site(copy)["span"])
    if ref:
        return name


def reference_outcomes(b, m):
    """A guard can end use of a reference on failure and reborrow it
    on success. Both paths must independently end the same binding.
    """
    from rv3_guard_positions import identity
    from rv3_scope_exits import evidence, both, ENDING
    from rv3_paths import cycle
    key = m.binding
    if (not m.hit or not key or not m.symbols[0] or m.symbols[1]
            or b.d.symbol_handles.get(m.symbols[0]) != m.handle
            or not m.id.startswith(m.symbols[0] + "@L") or m.column != b.d.columns.get(m.handle)
            or b.binding(m, m.handle) != key):
        return
    receipt = evidence(b, m)
    if not receipt:
        return
    ends, writes, name = receipt
    l = key.local
    place = dict(local=l, projection=[])
    if (len(ends) != 2 or len(writes) != 1 or not b.v[l]["immutable_ref"]
            or b.v[l]["guard_ref"] or b.v[l]["needs_drop"]):
        return
    view = only(info for n in b.kind["GuardView"] if (info := identity(b, n))
                and b.events[info[0]]["place"] == place)
    if not view:
        return
    issue, _, guard, _ = view
    switch = switches(b, guard[:2])
    if (not switch or guard[2] != guard[3] or both(b, ends) != switch[0]
            or not guard[7] <= key.start < key.stop <= guard[8]
            or b.d.physical.get(m.line) != guard[2]
            or not forced(b, b.events[issue]["at"][0], switch[0])):
        return
    at, edges = switch
    # The success clause says "on each pass". Check re-entry at the
    # actual guard switch and lexical enclosure of that expression.
    if not cycle(b, at) or not any(a <= guard[0] < guard[1] <= z
                                    for a, z, *_ in b.d.hir["loop"]):
        return
    failed = only(n for n in b.kind["ReferenceBranch"] if b.events[n]["place"] == place)
    used = only(n for n in b.kind["ReferenceLastUse"] if b.events[n]["place"] == place)
    if failed is None or used is None:
        return
    branch, last = b.events[failed], b.events[used]
    if (branch["place"] != place or last["place"] != place or branch["imaginary"]
            or last["also_defines"] or branch["at"] != b.blocks[at]["end"]
            or branch["successor"] != [edges[False], 0] or last["at"][0] != edges[True]
            or written_row(b, used) != guard[2] or b.site(used)["macros"]
            or not only(u for u in b.d.hir["use"] if u[4] == b.owner
                        and u[5:7] == (key.start, key.stop) and list(u[:2]) == b.site(used)["span"]
                        and u[-1] == key.name and guard[1] < u[0])):
        return
    take = only(n for n in b.peers(last["at"], "Borrow")
                if b.events[n]["place"] == dict(local=l, projection=["deref"])
                and b.events[n]["kind"] == "Shared")
    if take is None:
        return
    for result in (False, True):
        if only(n for n in ends if forced(b, edges[result], b.events[n]["at"][0])) is None:
            return
    source = b.d.source[guard[0]:guard[1]].decode()
    for i, words in enumerate(m.words):
        seq = clauses(words)
        failure = "no more direct uses" if i else "there are no more direct uses"
        success = "last direct use" if i else "this is the last direct use"
        require = [f"If the guard fails on L{m.line}, {failure} of the current reference in {name}.",
                   f"On each pass where {source}, {success} of the current reference in {name}.",
                   name + ENDING]
        observed = [s for s in seq if "If the guard " in s or "direct use" in s or " scope " in s]
        if observed != require:
            return
    return failed, used, take, ends



def inspect(d):
    # A second false edge retires the reference only on the actual
    # short-circuit path into that test. The two text styles must each
    # give the right input names, order and outcomes on that binding.
    marked=[m for m in d.marks if m.binding and any("If the guard fails on L" in w for w in m.words)]
    multiline = any(g[2] < g[3] for g in d.hir["guard"])
    if not marked and not d.hir["guard"]:
        return
    from rv3_observe import pointer_targets
    visible=list(pointer_targets(d))
    from rv3_guard_conditions import inspect as guard_conditions
    verified = guard_conditions(d, visible)
    from rv3_short_guard import inspect as lazy_releases
    verified.update(lazy_releases(d, visible))
    marked = [m for m in marked if m.id not in verified]
    if multiline:
        from rv3_guard_blocks import inspect as inspect_blocks
        handled = inspect_blocks(d, visible)
        marked = [m for m in marked if m.id not in handled]
    for m in marked:
        key=m.binding
        b=Body(d,d.bodies[key.body],visible)
        if not b.v[key.local]["immutable_ref"] and not pair(b, m):
            from rv3_guard_axes import retirement
            if not retirement(b, m):
                d.flag(m,"guard retirement",[key.local])
            continue
        if not pair(b, m):
            # A single guard has no second operand to inspect. Its
            # failed edge and successful use are checked together.
            if not reference_outcomes(b, m):
                d.flag(m,"guard outcomes",[key.local])
            else:
                d.stats["single guard limits"] += 1
            continue
        receipt = attempt(b, key.local)
        if not receipt:
            # Other lazy guards can also have a pair of scope ends.
            # Neither an inverted operand nor a third test certifies
            # the two-input direct-use limit below.
            d.stats["lazy guard retirements"] += 1
            continue
        ends,line,name,first,second,rhs=receipt
        a,z=input_name(b,first[0]),input_name(b,second[0])
        if not a or not z or a==z:
            continue
        origin=b.blocks[second[0]]["end"]
        edge=only(i for i in b.peers(origin,"ReferenceBranch",dict(local=key.local,projection=[]))
                  if not b.events[i]["imaginary"] and b.events[i]["successor"]==[second[1][False],0])
        if edge is None:
            continue
        expected=f"When {a} is {str(rhs).lower()} and {z} is false, "
        for style,claim in enumerate(("there are no more direct uses of the current reference in ",
                                      "no more direct uses of the current reference in ")):
            hits=[t.m for t in visible
                  if t.m.binding==key and t.m.handle==m.handle and t.m.column==name
                  and t.m.role=="dot" and t.m.line==t.m.end==d.physical[line]
                  and t.m.endpoints==(m.handle,None) and b.binding(t.m,m.handle)==key
                  for path,text in t.words[style]
                  if path==expected and text==claim+name+"."]
            if len(hits)!=1:
                d.flag(m,"guard direct limit",[key.local,edge,expected,len(hits)],style)
            else:
                d.stats["second guard limit"]+=1
