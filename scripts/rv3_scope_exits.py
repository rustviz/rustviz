"""A single lexical end shown for both outcomes of a test.

Read two *different* compiler occurrences on the same column. Recover the
switch by walking backwards, then try to bypass the end on each normal
continuation. An owner's two drop sites must also have independent,
unconditional witnesses in the elaborated drop graph.
"""
import re
from rv3_calls import call
from rv3_contact import column
from rv3_destruction import single_runtime
from rv3_link_exits import endpoint
from rv3_observe import Body, only, pointer_targets, quote
from rv3_paths import check_path, direct_outcome, outcomes, written_row


ENDING = " goes out of scope on both paths."
PASS = re.compile(r"On each pass where [\w.]+\([\w.]*\) is (?:true|false), ")


def forced(b, start, stop):
    """Every normal continuation reaches stop. Exclude even a possible cycle."""
    pending = [(start, False)]
    seen = {}
    while pending:
        k, finish = pending.pop()
        if finish:
            seen[k] = True
            continue
        block = b.blocks[k]
        if block["cleanup"] or not block["real"] or seen.get(k) is False:
            return False
        if k == stop or seen.get(k):
            continue
        seen[k] = False
        pending.append((k, True))
        edges = [(t, j) for t, j in block["targets"] if not b.blocks[t]["cleanup"]]
        if not edges or any(j or t in block.get("invalid", ()) for t, j in edges):
            return False
        pending.extend((t, False) for t, _ in edges)
    return True


def both(b, ends):
    legs = [outcomes(b, b.events[n]["at"][0]) for n in ends]
    cut = only((x, y) for x in legs[0] for y in legs[1]
               if x[0] == y[0] and x[0] in ("variant", "bool") and x[1] != y[1]
               and x[2] == y[2] and x[3] != y[3])
    if not cut:
        return
    split = cut[0][2]
    bb = b.blocks[split]
    if (len(bb["targets"]) != 2 or sorted(bb["targets"]) != sorted([[x[3], 0] for x in cut])
            or not all(forced(b, x[3], b.events[n]["at"][0]) for x, n in zip(cut, ends, strict=True))):
        return
    return split


def evidence(b, m):
    key = m.binding
    if (not key or key.body != b.body or m.role not in ("dot", "call") or m.lane
            or m.endpoints != (m.handle, None) or m.line != m.end
            or key != b.d.chosen.get(m.handle) or (key.start, key.stop) not in b.d.tokens[m.handle]):
        return
    l = key.local
    # A call can expose the adjacent dot's text in the viewer. Require
    # the original dot as well. Only that dot supplies a ledger receipt.
    if m.role == "call" and not only(x for x in b.participants[l] if x.m.role == "dot"
                                    and x.m.binding == key and x.m.endpoints == m.endpoints
                                    and x.m.line == m.line == x.m.end and x.m.lane == m.lane
                                    and x.m.words == m.words):
        return
    name = column(b, l, m)
    if not name or b.root(l) != key.name:
        return
    ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
    if (len(ends) != 2 or b.site(ends[0])["span"] != b.site(ends[1])["span"]
            or any(not endpoint(b, n) or written_row(b, n) != m.line for n in ends)):
        return
    split = both(b, ends)
    writes = b.defs[l]
    if (split is None or not writes or not b.v[l].get("pattern")
            or not all(b.events[i]["k"] == "Assignment" and not b.events[i]["place"]["projection"]
                       and forced(b, b.events[i]["at"][0], split) for i in writes)):
        return
    # No incoming path may reach the switch without establishing the
    # binding. In an or-pattern, either definition can be the last one.
    remaining = [split]
    seen = set()
    while remaining:
        k = remaining.pop()
        if k in seen or any(b.events[i]["at"][0] == k for i in writes):
            continue
        seen.add(k)
        if not k or not b.pred.get((k, 0)):
            return
        remaining.extend(j for j, _ in b.pred[k, 0])
    sites = [n for n in b.users[l] if b.events[n]["k"] == "DropSite" and
             not b.blocks[b.events[n]["at"][0]]["cleanup"]]
    ids = list(ends)
    if b.v[l]["needs_drop"]:
        if len(sites) != 2:
            return
        for n in ends:
            event = b.events[n]
            site = only(i for i in sites if b.events[i]["place"] == event["place"]
                        and b.events[i]["normal"] == event["at"] and b.site(i)["span"] == b.site(n)["span"])
            if site is None or b.rows[site]["rule"]:
                return
            run = single_runtime(b, site)
            if run is None or b.rows[run]["rule"]:
                return
            ids.extend([site, run])
    elif sites:
        return
    return ids, writes, name


def receipt(b, t, problems=None):
    info = evidence(b, t.m)
    if not info:
        return
    ids, via, name = info
    full = [quote(name + ENDING)]
    short = full.copy()
    if len(ids) > 2:
        # Both forms denote the same proved whole drop. Require one
        # matched pair, never a resource claim on only one style.
        value = any(body in ("Its value is dropped.", "Value dropped.")
                    for seq in t.words for _, body in seq)
        full.append(quote("Its value is dropped." if value else "Its resource is dropped."))
        short.append(quote("Value dropped." if value else "Resource dropped."))

    def unqualified(m, seq, start, width):
        return (not any(cue for cue, _ in seq[start:start+width])
                and sum(ENDING in body for _, body in seq) == 1
                and (width > 1 or start+1 == len(seq) or seq[start+1][1] not in
                     ("Resource dropped.", "Its resource is dropped.", "Its value is dropped.", "Value dropped.")))

    hit = t.match(full, short, context=unqualified)
    if hit:
        return ids, via, hit
    if problems is not None:
        for mode, expected in enumerate((full, short)):
            seq = t.words[mode]
            if not any(unqualified(t.m, seq, i, len(expected))
                       and all(re.fullmatch(rx, seq[i+j][1]) for j, rx in enumerate(expected))
                       for i in range(len(seq)+1-len(expected))):
                problems.append(mode)


def repeated_exits(b):
    for t in (item for group in b.participants.values() for item in group):
        if t.m.role != "dot" or ENDING not in t.m.words[0]:
            continue
        entry = receipt(b, t)
        if entry:
            ids, via, hit = entry
            b.record(ids, [hit], "scope end on both outcomes after binding", via=via)


def loop_exits(b, t):
    """Check a repeated scope ending selected by the value of a loop
    call. SwitchInt may switch directly on a call even under unary !."""
    m = t.m
    l = m.binding.local
    name = column(b, l, m)
    ends = [i for i in b.users[l] if b.events[i]["k"] == "ScopeEnd"]
    if (not name or m.lane or m.role != "dot" or m.endpoints != (m.handle, None)
            or len(ends) != 2 or not b.v[l]["needs_drop"]
            or any(not endpoint(b, i) or written_row(b, i) != m.line for i in ends)):
        return
    k = both(b, ends)
    if k is None:
        return
    sw = b.blocks[k]
    tested = sw["tested"]
    writer = only(b.defs[tested["local"]])
    if writer is None or tested["projection"]:
        return
    result = b.events[writer]
    actual = call(b, writer) if result["k"] == "CallResult" else None
    if (not actual or not actual.written or actual.target() != actual.function
            or result["type"] != "bool" or result["place"] != tested or result["successor"] != sw["end"]
            or actual.written[:2] != tuple(b.site(writer)["span"]) or b.site(writer)["macros"]):
        return
    expected = [[], []]
    for i in ends:
        end = b.events[i]
        n = only(j for j in b.users[l] if b.events[j]["k"] == "DropSite"
                 and b.events[j]["normal"] == end["at"] and b.events[j]["place"] == end["place"])
        if n is None:
            return
        site = b.events[n]
        branch = direct_outcome(b, k, site["at"][0])
        if not branch or branch[0] != "bool" or b.site(n)["span"] != b.site(i)["span"]:
            return
        cue = f"On each pass where {b.source(writer)} is {str(branch[1]).lower()}, "
        if not check_path(b, i, m, cue):
            return
        dropped = single_runtime(b, n) is not None
        if not dropped and (end["place"] not in site["absent"] or end["place"] in site["initialized"]
                            or site["drop_live"] or site["replace"] or not site["tracked"]
                            or next(iter(b.peers(site["at"], "RuntimeDrop")), None) is not None):
            return
        for style, words in enumerate(expected):
            finish = "leaves scope." if style and not dropped else "goes out of scope."
            words.append((cue, name + " " + finish))
            if dropped:
                words.append(("", "Resource dropped." if style else "Its resource is dropped."))
    return expected


def expanded_question(d, raw):
    """A unique, copied operand of a macro-local ? in a let condition.

    Use the independent HIR walk and the real compiler operations, never
    a shared English macro prefix or a V2 proof. The normal scope pair
    still has to pass after_question's three-endpoint check.
    """
    body = raw["body"]
    questions = [q for q in d.hir["question"] if q[4] == body]
    if len(questions) != 1:
        return
    a, z, row, last, _ = questions[0]
    name = d.source[a:z].decode()
    visible = re.fullmatch(r"(\w+)!\((\w+)\)", name)
    if not visible or row != last or len(name) > 42:
        return
    macro, operand = visible.groups()
    # The complete right operand of the conjunction is the expansion.
    legs = [l for l in d.hir["leg"] if l[-1] == "if" and l[4] == body and l[12] == z]
    if len(legs) != 1:
        return
    terms = only(op for op in d.hir["operation"] if op[-1] == "binary" and op[4] == body
                 and op[:2] == legs[0][11:13] and op[10:12] == (a, z))
    if not terms or d.source[terms[7]:a].strip() != b"&&":
        return
    intro = only(t for t in d.hir["test"] if t[4] == body and t[:2] == terms[6:8])
    if not intro:
        return
    def slot(start, stop):
        used = only(u for u in d.hir["use"] if u[4] == body and u[:2] == (start, stop))
        if not used:
            return
        return only((local, n["name"]) for local, v in enumerate(raw["vars"])
                    for n in v.get("names", []) if not n["place"]["projection"]
                    and tuple(n["source"]["callsite"]) == used[5:7])
    arg = only(t for t in d.hir["argument"] if t[4] == body and a < t[0] < t[1] < z)
    if not arg or d.source[slice(*arg[:2])].decode() != operand:
        return
    sender = slot(*arg[:2])
    owner = slot(*intro[10:12])
    binding = only((local, n["name"]) for local,v in enumerate(raw["vars"]) for n in v.get("names", [])
                   if intro[6] <= n["source"]["callsite"][0] < n["source"]["callsite"][1] <= intro[7]
                   and not n["place"]["projection"])
    if not sender or sender[1] != operand or not owner or not binding:
        return
    blocks = raw["blocks"]
    events = [e for e in raw["events"] if not blocks[e["at"][0]]["cleanup"]]
    def origin(at):
        return raw["sites"]["bb%d[%d]" % tuple(at)]
    def op(lang):
        return only((bb, k) for k, bb in enumerate(blocks)
                    if bb.get("lang") == lang and bb["real"] and not bb["cleanup"])
    branch, exit = op("TryBranch"), op("FromResidual")
    if not branch or not exit:
        return
    enter, i = branch
    residual, j = exit
    call = enter["end"]
    write = residual["end"]
    first = origin(call)
    if (len(first["macros"]) != 1 or first["macros"][0][1] != macro
            or enter["callee"] != "std::ops::Try::branch"
            or not residual["callee"].endswith("FromResidual::from_residual")
            or any(origin(p)["macros"] != first["macros"] or origin(p)["callsite"] != [a,z]
                   or "Desugaring(QuestionMark)" not in origin(p)["lowering"] for p in (call,write))):
        return
    where = [i,call[1]-1]
    initial = only(e for e in events if e["k"] == "Assignment" and e["at"] == where)
    copied = only(e for e in events if e["k"] == "Copy" and e["at"] == where)
    moved = only(e for e in events if e["k"] == "Move" and e["at"] == call)
    result = only(e for e in events if e["k"] == "CallResult" and e["at"] == call)
    returned = only(e for e in events if e["k"] == "CallResult" and e["at"] == write)
    root = lambda x: dict(local=x,projection=[])
    if (not initial or not copied or not moved or not result or not returned
            or initial["op"] != "Use" or not copied["copy_type"] or copied["place"] != root(sender[0])
            or origin(where)["callsite"] != list(arg[:2]) or moved["place"] != initial["place"]
            or moved["place"]["projection"] or returned["place"] != root(0) or not result["successor"]):
        return
    next_block = result["successor"][0]
    test = blocks[next_block]
    read = only(e for e in events if e["k"] == "Assignment" and e.get("input") == result["place"]
                and e["at"][0] == next_block and e.get("variants"))
    if (not read or test.get("tested") != read["place"] or read["at"][1] >= test["end"][1]
            or not result["type"].startswith("std::ops::ControlFlow<")
            or not test.get("switch") or len(test["switch"]) != 2 or not test["real"]):
        return
    pairs = dict(test["switch"])
    vs = sorted((v["name"],v["tag"],v["index"],v["arity"]) for v in read["variants"])
    if (vs != [("Break","1",1,1),("Continue","0",0,1)] or set(pairs) != {"0","1"}
            or pairs["0"] == pairs["1"] or any([k,0] not in test["targets"]
            or k in test.get("invalid",()) or blocks[k]["cleanup"] for k in pairs.values())):
        return
    # Recover the actual argument and payload of Some, including
    # the parameter that can no longer drop that payload on return.
    va, vb, vs = (raw["vars"][x[0]] for x in (owner, sender, binding))
    if (not va["arg"] or va["ty"] != "std::option::Option<std::string::String>"
            or not vb["copy_type"] or vb["ty"] != "std::option::Option<bool>"
            or vs["arg"] or vs["ty"] != "std::string::String"
            or not vs["needs_drop"] or vs["pattern"]["callsite"] != list(intro[6:8])):
        return
    payload = dict(local=owner[0], projection=[dict(downcast=1),dict(field=0)])
    item = root(binding[0])
    pick = only(e for e in events if e["k"] == "Assignment" and e.get("input") == root(owner[0])
                and e["op"] == "Discriminant")
    load = only(e for e in events if e["k"] == "Move" and e["place"] == payload and e["move_out"])
    store = only(e for e in events if e["k"] in ("Assignment", "CallResult") and e["place"] == item)
    if (not pick or not load or not store or store["at"] != load["at"]
            or store["op"] != "Use" or load["copy_type"] or load["type"] != vs["ty"]
            or store["at"][0] != i or store["at"][1] >= where[1]
            or origin(store["at"])["callsite"] != vs["source"]["callsite"]
            or sorted((v["name"],v["tag"],v["index"],v["arity"]) for v in pick["variants"])
                != [("None","0",0,0),("Some","1",1,1)]
            or any(e["k"] in ("Assignment","CallResult") and e["place"]["local"] == owner[0] for e in events)):
        return
    select = blocks[pick["at"][0]]
    if (select.get("tested") != pick["place"] or not select.get("switch")
            or len(select["switch"]) != 1 or select["switch"][0][0] != "1"
            or select["switch"][0][1] == select["otherwise"]
            or [select["switch"][0][1],0] not in select["targets"]):
        return
    from types import SimpleNamespace
    cfg = SimpleNamespace(blocks=blocks)
    normal, early = pairs["0"], pairs["1"]
    # Require distinct live drops on both normal legs and the residual.
    # Every one has a matching scope end and an unconditional destructor.
    drops = [e for e in events if e["k"] == "DropSite" and e["place"] == item]
    stops = {tuple(e["at"]) for e in events if e["k"] == "ScopeEnd" and e["place"] == item}
    actual = [e for e in raw["runtime"] if not e["cleanup"]]
    sites = [e for e in actual if e["place"] == item]
    if (len(drops) != 3 or len(stops) != 3 or len(sites) != 3
            or any(e["replace"] or not e["drop_live"] or not e["normal"]
                   or item not in e["initialized"] or item in e["absent"] for e in drops)
            or any(e["guard"] is not None for e in sites)
            or {tuple(e["normal"]) for e in drops} != stops
            or {tuple(e["at"]) for e in drops} != {tuple(e["at"]) for e in sites}
            or any(e["place"]["local"] == owner[0] for e in actual)
            or not returned["successor"] or not forced(cfg,select["switch"][0][1],i)
            or not forced(cfg,early,j)):
        return
    after = returned["successor"][0]
    last = only(e for e in drops if forced(cfg,after,e["at"][0]))
    if not last:
        return
    param = only(e for e in events if e["k"] == "DropSite" and e["place"] == root(owner[0])
                 and forced(cfg,last["normal"][0],e["at"][0]))
    if (not param or param["replace"] or payload not in param["absent"]
            or payload in param["initialized"]):
        return
    final = blocks[normal]
    tested = final.get("tested")
    if (not tested or tested["projection"] or raw["vars"][tested["local"]]["ty"] != "bool"
            or len(final.get("switch",())) != 1 or final["switch"][0][0] != "0"
            or final["switch"][0][1] == final["otherwise"]):
        return
    targets = [final["switch"][0][1],final["otherwise"]]
    # The positive edge must actually enter the source then block.
    # Negation in the expansion can reverse the targets without a
    # visible Not operation. Follow the copied Continue payload and the
    # selected arm, even if the macro and argument have the same names.
    def copied_from(place, limit):
        written = only(e for e in events if e["k"] in ("Assignment","CallResult") and e["place"] == place)
        if (not written or written["at"][0] != normal or written["at"][1] >= limit
                or written.get("op") != "Use" or written.get("type") != "bool"):
            return
        return only(e for e in events if e["k"] == "Copy" and e["at"] == written["at"]
                    and e["type"] == "bool" and e["copy_type"])
    seen = copied_from(tested, final["end"][1])
    if not seen or seen["place"]["projection"]:
        return
    value = copied_from(seen["place"], seen["at"][1])
    if not value or value["place"] != dict(local=result["place"]["local"],
                                            projection=[dict(downcast=0),dict(field=0)]):
        return
    then, stop = legs[0][:2]
    used = [e["at"][0] for e in events if e["k"] in ("Borrow","Assignment","CallResult")
            and then < origin(e["at"])["callsite"][0] < origin(e["at"])["callsite"][1] < stop]
    if not any(forced(cfg,targets[1],i) and not forced(cfg,targets[0],i) for i in used):
        return
    others = [e for e in drops if e is not last]
    at = [only(e["at"][0] for e in others if forced(cfg,dest,e["at"][0])) for dest in targets]
    if None in at or at[0] == at[1] or any([dest,0] not in final["targets"] for dest in targets):
        return
    from rv3_question_paths import Branch
    values = [Branch(tuple(call), next_block, pairs[str(n)], not n, (a,z), row) for n in (0,1)]
    # Marks carry physical rows. Only line numbers printed in a caption
    # need to be mapped back to the visible line numbering.
    label = only(x for x,y in d.physical.items() if y == row)
    parameters = [e for e in events if e["k"] == "DropSite" and e["place"] == root(owner[0])]
    end = origin(param["at"])
    if (not label or len(parameters) != 2 or end.get("macros")
            or d.source[slice(*end["callsite"])] != b"}"
            or any(origin(e["at"])["callsite"] != end["callsite"] or e["replace"]
                   or payload not in e["absent"] for e in parameters)):
        return
    ordinary = only(e for e in parameters if e is not param)
    if (not ordinary or not all(forced(cfg,e["normal"][0],ordinary["at"][0]) for e in others)
            or not forced(cfg,select["otherwise"],ordinary["at"][0])):
        return
    return SimpleNamespace(name=name, operand=sender, owner=owner, binding=binding, line=row,
                           label=label, end=end["line"],
                           branches=values, write=tuple(write), brace=legs[0][3])


def invocation_clause(s, m, d):
    """Require the actual subject and both complete readings, including
    the suffix at the parameter's final return and the separate arrow.
    """
    sources = [d.bodies[m.binding.body]] if m.binding else d.bodies.values()
    seen = [proof for raw in sources if (proof := expanded_question(d, raw))]
    if len(seen) != 1 or not m.hit or m.lane or m.line != m.end:
        return
    q = seen[0]
    call = q.name
    _, arg = q.operand
    _, owner = q.owner
    _, binding = q.binding
    when = f"When {call} returns early, "
    def matches(long, short):
        from rv3_words import clauses
        return (tuple(m.words) == (long, short)
                and any(s in clauses(txt) for txt in (long, short)))
    if (m.role == "fn" and m.line == q.line and m.binding is None
            and not m.column and m.symbols == ("↩", "") and m.endpoints == (None, None)):
        if matches(when+"the call to FromResidual::from_residual supplies this function’s return value.",
                   when+"FromResidual::from_residual’s result is returned."):
            return "return"
        return
    if (m.role != "dot" or not m.binding or m.binding.name != m.column
            or m.endpoints != (m.handle, None) or d.chosen.get(m.handle) != m.binding
            or (m.binding.start, m.binding.stop) not in d.tokens[m.handle]):
        return
    pair = (m.binding.local, m.column)
    if pair == q.operand and m.line == q.line:
        if matches(f"When Rust matches Some, this copies the value in {arg}. "
                   f"The ? operator inside {call} receives a copy of {arg}.",
                   f"When Rust matches Some, copy from {arg}. Pass a copy of {arg} to ? inside {call}."):
            return "copy"
    if pair == q.binding:
        if m.line == q.line:
            effect = when + f"{binding} goes out of scope. "
            if matches(f"When Rust matches Some, {binding} now holds a String moved from the String in {owner}. "
                       + effect + "Its resource is dropped.",
                       f"When Rust matches Some, {binding} gets a String moved from the String in {owner}. "
                       + effect + "Resource dropped."):
                return "scope"
        if m.line == q.brace:
            text = f"When {call} finishes without returning early, {binding}" + ENDING
            if matches(text + " Its resource is dropped.", text + " Resource dropped."):
                return "scope"
    if pair == q.owner and m.line == q.end:
        start = f"When {call} returns early on L{q.label}, "
        if matches(f"Parameter {owner} goes out of scope when the function returns. "
                   f"If the function reaches the end without returning early, any String in {owner} has moved out, "
                   "so nothing is left to drop. "
                   + start + f"any String in {owner} was moved out. There's nothing left in {owner} to drop.",
                   f"{owner} goes out of scope on return. Without an early return, no String is left to drop. "
                   + start + f"{owner} has no String left to drop."):
            return "drop"


def question_input(b, arm, switch=None):
    """Follow the spelled operand to Try::branch. For an actual condition,
    also follow the Continue payload all the way to the bool switch."""
    from rv3_contact import resolved_use
    from rv3_link_try import alternatives, operator, read_into
    from rv3_transfers import using

    decoded = operator(b,arm.call)
    if not decoded:
        return
    c, _, maker = decoded
    n = using(b,maker)
    if n is None or not read_into(b,maker,n):
        return
    x = b.events[n]
    l = x["place"]["local"]
    site = b.site(n)
    name = b.root(l)
    if (not name or x["place"]["projection"] or x["fields"] or site["macros"]
            or site["span"] != site["callsite"] or not resolved_use(b,l,site["span"],True)
            or b.d.source[slice(*arm.span)] != (name+"?").encode()):
        return
    legs = alternatives(b,c)
    if not legs:
        return
    if switch is None:
        return name,l
    if arm.leg != switch[0] or not b.blocks[arm.leg].get("tested"):
        return
    tested = b.blocks[arm.leg]["tested"]
    selector = only(j for j in b.peers(switch,"Move") if b.events[j]["op"] == "SwitchInt"
                    and b.events[j]["place"] == tested and b.events[j]["type"] == "bool")
    if selector is None:
        return
    write = b.definition(selector)
    read = None if write is None else using(b,write)
    success = legs[0][0]
    if (read is None or not read_into(b,write,read) or b.events[read]["k"] != "Copy"
            or b.events[read]["place"] != b.events[success]["place"]
            or not b.reaches(success,read) or b.events[read]["type"] != "bool"
            or only(b.defs[b.events[read]["place"]["local"]]) != success):
        return
    return name,l


def let_outcomes(b, m, *, detailed=False):
    """Read every ordinary outcome and each early return independently.
    Recover individual ? operations by HIR span and typed control flow.
    The last two drop sites need not have the same destructor.
    """
    from rv3_departures import routes
    from rv3_destruction import verify_retained
    from rv3_paths import backward
    from rv3_question_paths import branches, spelling

    key, d = m.binding, b.d
    if (not key or not m.hit or key.body != b.body or m.role != "dot" or m.lane
            or m.line != m.end or m.endpoints != (m.handle, None)
            or key != d.chosen.get(m.handle) or (key.start,key.stop) not in d.tokens[m.handle]):
        return
    l = key.local
    name = column(b,l,m)
    var = b.v[l]
    copy = var["copy_type"] and var["ty"] in ("usize","u8","u16","u32","u64","u128","isize","i8","i16","i32","i64","i128")
    if (not name or name != m.column or b.root(l) != key.name or not var.get("pattern")
            or copy == var["needs_drop"]):
        return
    test = only(x for x in d.hir["test"] if x[4] == b.owner
                and list(x[6:8]) == var["pattern"]["callsite"])
    assign = only(b.defs[l])
    if (not test or assign is None or b.events[assign]["k"] != "Assignment"
            or b.events[assign]["op"] != "Use" or b.events[assign]["place"]["projection"]
            or b.site(assign)["callsite"] != var["source"]["callsite"]):
        return
    origin = b.events[assign]["at"]
    if copy:
        x = only(e for e in b.events if e["k"] == "Copy" and e["at"] == origin)
        if (not x or x["move_out"] or not x["copy_type"] or x["type"] != var["ty"]
                or any(e["place"]["local"] == l for e in b.raw["runtime"])):
            return
    elif not only(e for e in b.events if e["k"] == "Move" and e["at"] == origin and e["move_out"]):
        return
    # Flatten only short-circuit conjunctions rooted in this exact
    # pattern. Neither a test in the body nor another declaration counts.
    span = test[:2]
    parts = []
    while len(parts) < 3:
        op = only(x for x in d.hir["operation"] if x[4] == b.owner and x[-1] == "binary"
                  and x[6:8] == span and d.source[x[7]:x[10]].strip() == b"&&")
        if not op:
            break
        span = op[:2]
        parts.append(op[10:12])
    leg = only(x for x in d.hir["leg"] if x[4] == b.owner and x[-1] == "if" and x[11:13] == span)
    if not leg or m.line != leg[3] or not 1 <= len(parts) <= 3:
        return
    questions = [q[:2] for q in d.hir["question"] if q[4] == b.owner]
    all_arms = list(branches(b))
    if len(all_arms) != 2*len(questions) or {q.span for q in all_arms} != set(questions):
        return
    here = [p for p in parts if p in questions]
    prior = [q for q in questions if q not in here]
    if not here or prior and (len(prior) != 1 or len(parts) != 1):
        return
    if copy and (prior or len(here)!=1 or len(parts)<2):
        return
    if prior:
        previous = only(a for a in all_arms if a.success and a.span == prior[0])
        if not previous or not question_input(b,previous) or backward(b,origin[0],previous.split) != previous.leg:
            return

    ends = [i for i in b.users[l] if b.events[i]["k"] == "ScopeEnd"]
    sites = [i for i in b.users[l] if b.events[i]["k"] == "DropSite"
             and not b.blocks[b.events[i]["at"][0]]["cleanup"]]
    if (len(ends) != 2+len(here) or len(sites) != (0 if copy else len(ends))
            or any(not endpoint(b,i) or written_row(b,i) != m.line for i in ends)
            or any(b.site(i)["span"] != b.site(ends[0])["span"] for i in sites+ends)):
        return
    drops = {}
    source = routes(d,b.raw)
    paths = {}
    for end in ends:
        event = b.events[end]
        if copy:
            drops[end] = end
            paths[end] = list(source.origins(event["at"]))
            continue
        i = only(i for i in sites if b.events[i]["normal"] == event["at"]
                 and b.events[i]["place"] == event["place"])
        if i is None or b.events[i]["replace"] or not b.events[i]["drop_live"]:
            return
        drops[end] = i
        paths[end] = list(source.origins(event["at"]))
    normal = [n for n in ends if paths[n] == [None]]
    if len(normal) != 2 or len(set(drops.values())) != len(ends):
        return

    def block(n):
        return b.events[n]["at"][0]

    def reaches(start, stop):
        return (start[1] <= stop[1] if start[0] == stop[0] else forced(b,start[0],stop[0]))

    def boolean(term):
        def matching(k,x):
            if x["cleanup"] or not x.get("tested"):
                return
            info = b.sites["bb%d[%d]" % tuple(x["end"])]
            if info["macros"] or tuple(info["callsite"]) != term or len(x["targets"]) != 2:
                return
            arms = [direct_outcome(b,k,t) for t,n in x["targets"] if not n]
            if len(arms) != 2 or not all(a and a[0] == "bool" for a in arms):
                return
            choices = {a[1]:a[3] for a in arms}
            if set(choices) == {False, True} and choices[False] != choices[True]:
                return x["end"], choices
        return only(t for k,x in enumerate(b.blocks) if (t := matching(k,x)))

    start = origin
    rejection = None
    words = []
    evidence = []
    inputs = []
    early = set()
    for term in parts:
        gate = boolean(term)
        if not gate:
            return
        switch, legs = gate
        if term in here:
            yes = only(a for a in all_arms if a.success and a.span == term)
            no = only(a for a in all_arms if not a.success and a.span == term)
            if (not yes or not no or yes.call != no.call or yes.split != no.split or yes.leg == no.leg
                    or not reaches(start,b.events[yes.call]["at"]) or not forced(b,yes.leg,switch[0])):
                return
            operand = question_input(b,yes,switch)
            if not operand:
                return
            word = operand[0]+"?"
            if (not re.fullmatch(r"\w+\?",word)
                    or word in words and (operand!=inputs[0] or any(x!=word for x in words))):
                return
            inputs.append(operand)
            words.append(word)
            x = only((n,dep) for n in ends if len(paths[n]) == 1 for dep in paths[n]
                     if dep and dep.residual and dep.span == term)
            if not x:
                return
            n, dep = x
            if (not forced(b,no.leg,dep.write[0]) or not forced(b,dep.write[0],block(drops[n]))
                    or backward(b,block(n),no.split) != no.leg or not copy and single_runtime(b,drops[n]) is None):
                return
            early.add(n)
            evidence.append((yes,no))
        elif not reaches(start,switch):
            return
        target = only(n for n in normal if forced(b,legs[False],block(drops[n])))
        if target is None or rejection is not None and rejection != target:
            return
        rejection = target
        start = (legs[True],0)
    accepted = only(n for n in normal if forced(b,start[0],block(drops[n])))
    if (accepted is None or accepted == rejection or len(early) != len(here)
            or not copy and single_runtime(b,drops[rejection]) is None):
        return
    if copy:
        [(yes,no)] = evidence
        line = only(i for i,p in d.physical.items() if p == no.row)
        if line is None or yes.row!=no.row:
            return
        condition = f"If {name} is bound and the condition finishes without returning early, {name} goes out of scope."
        expected = [f"When ? returns early on L{line}, {name} {verb} scope. "+condition
                    for verb in ("goes out of","leaves")]
        if tuple(expected)==tuple(m.words):
            return (normal,evidence) if detailed else normal
        return
    positive = drops[accepted]
    direct = single_runtime(b,positive)
    root = dict(local=l,projection=[])
    moved = [b.events[i] for i in b.users[l] if b.events[i]["k"] == "Move"
             and not b.blocks[block(i)]["cleanup"]]
    effects = ("Its resource is dropped.","Resource dropped.")
    if direct is not None:
        if moved:
            return
        if prior:
            chosen = words[0]
            first = question_input(b,previous)
            if first[0] == inputs[0][0]:
                if previous.span[1]>=here[0][0]:
                    return
                if first==inputs[0]:
                    chosen = "the second "+chosen
                else:
                    specific = spelling(b,evidence[0][0])
                    if not specific or not specific.startswith(chosen+" on L"):
                        return
                    chosen = specific
            head = f"When {chosen} succeeds, {name}" + ENDING
        elif len(parts) in (2,3):
            head = f"If {name} is bound and the condition finishes without returning early, {name} goes out of scope."
        else:
            return
        readings = tuple(head+" "+effect for effect in effects)
    else:
        if prior or len(parts) != 1 or len(moved) != 1 or not moved[0]["move_out"]:
            return
        event = b.events[positive]
        run = only(e for e in b.raw["runtime"] if e["at"] == event["at"] and not e["cleanup"])
        if not run or run.get("variant_gate") or run["place"]["local"] != l:
            return
        graph = {x["bb"]:x for x in b.raw["runtime_graph"]}
        if verify_retained(b,event,run,graph) != run["place"]:
            return
        consumed = moved[0]["place"]
        if (consumed not in event["absent"] or root not in event["initialized"]
                or not forced(b,moved[0]["at"][0],block(positive))):
            return
        if run["guard"]:
            if consumed != root or run["place"] != root:
                return
            action = (f"Rust checks a drop flag and drops {name} only if it still holds a value.",
                      f"{name} dropped if initialized.")
        else:
            if (var["ty"] != "(std::string::String, std::string::String)"
                    or not forced(b,start[0],moved[0]["at"][0])):
                return
            gone = only(i for i in (0,1) if consumed["projection"] == [dict(field=i)])
            if gone is None or run["place"]["projection"] != [dict(field=1-gone)]:
                return
            action = (f"{name}.{gone} was moved out, so Rust drops only {name}.{1-gone}.",
                      f"{name}.{gone} moved out; {name}.{1-gone} dropped.")
        readings = tuple(f"When {words[0]} is false, {name} goes out of scope. {why} "
                         f"When {words[0]} is true, {detail} Then {name} {end} scope."
                         for why, detail, end in zip(effects,action,("goes out of","leaves"),strict=True))
    if tuple(m.words) == readings:
        return (normal,evidence) if detailed else normal


def matched_operand(b, m, prefix, word):
    """Return the exact selecting branch, including the covered member
    of a joined dot. Both distinct physical triggers must be present,
    carry their own HIR lane and contribute their own sentences.
    """
    if (not m.binding or m.binding.body != b.body or m.role != "dot" or not m.hit
            or m.line != m.end or m.endpoints != (m.handle,None)):
        return
    name = m.column
    if re.fullmatch(r"When (?:the second )?\w+\?(?: on L\d+)? succeeds, ",prefix) and word == name+ENDING:
        checked = let_outcomes(b,m,detailed=True)
        if checked and len(checked[1]) == 1 and m.words[0].startswith(prefix+word):
            return checked[1][0][0]
        return
    if (word != name+" goes out of scope." or not re.fullmatch(r"When \w+\? fails, ",prefix)
            or m.words[0].count(word) != 2):
        return
    d = b.d
    brace = only(x for x in d.marks if x.role == "dot" and x.binding == m.binding
                 and x.handle == m.handle and x.hit and x.words[0].startswith(f"If {name} is bound and "))
    if not brace:
        return
    checked = let_outcomes(b,brace,detailed=True)
    if not checked or len(checked[1]) != 2:
        return
    from rv3_question_paths import spelling
    from rv3_departures import routes
    paths = routes(d,b.raw)
    candidates = [x for x in d.marks if x.role == "dot" and x.binding == m.binding and x.column == name
                  and x.handle == m.handle and x.endpoints == m.endpoints and x.line == x.end == m.line
                  and x.words == m.words]
    if len(candidates) != 2 or sum(bool(x.hit) for x in candidates) != 1 or m != only(x for x in candidates if x.hit):
        return
    position = None
    result = None
    readings = [[],[]]
    for _,arm in checked[1]:
        q = spelling(b,arm)
        if not q or arm.row != m.line:
            return
        def selects(x):
            branch = paths.lowered.get(x.lane)
            return (branch and branch[-2:] == ("question","Break")
                    and branch[7:9] == arm.span and paths.lane(x,arm.span))
        mark = only(x for x in candidates if selects(x))
        if not mark:
            return
        node = only(x for x in d.panel.iter() if x.get("data-rv-id") == mark.id)
        if node is None:
            return
        center = only((c.get("cx"),c.get("cy")) for c in node.iter() if c.get("cx") and c.get("cy"))
        if not center or position and center != position:
            return
        position = center
        head = f"When {q} fails, "
        for style,part in enumerate(("Its resource is dropped.","Resource dropped.")):
            line = head+word+" "+part
            if node.get(("data-tooltip-text","data-tooltip-brief")[style]) != line:
                return
            readings[style].append(line)
        if prefix == head:
            result = arm
    if all(" ".join(seq) == visible for seq,visible in zip(readings,m.words,strict=True)):
        return result


def condition_failure(b,m):
    """All coincident failure dots must really have the same effect.
    Inspect their physical words and distinct lowered arms before the
    viewer combines equal strings into one visible reading."""
    from rv3_departures import routes
    if (not m.hit or not m.binding or m.binding.body!=b.body or m.role!="dot"
            or m.line!=m.end or m.endpoints!=(m.handle,None) or not m.lane
            or not m.words[0].startswith(("If either ","If any of the three "))):
        return
    d = b.d
    brace = only(x for x in d.marks if x.hit and x.role=="dot" and x.binding==m.binding
                 and x.handle==m.handle and not x.lane and x.words[0].startswith(f"If {m.column} is bound and "))
    if not brace:
        return
    result = let_outcomes(b,brace,detailed=True)
    if not result or len(result[1]) not in (2,3):
        return
    arms = [a for _,a in result[1]]
    text = d.source[slice(*arms[0].span)].decode()
    count = len(arms)
    if any(a.row!=m.line or d.source[slice(*a.span)].decode()!=text for a in arms):
        return
    head = "If either "+text if count==2 else "If any of the three "+text+" operations"
    want = [head+f" returns early, {m.column} goes out of scope. "+why
            for why in ("Its resource is dropped.","Resource dropped.")]
    if list(m.words)!=want:
        return
    group = [x for x in d.marks if x.role=="dot" and x.binding==m.binding and x.handle==m.handle
             and x.endpoints==m.endpoints and x.column==m.column and x.line==x.end==m.line and list(x.words)==want]
    if len(group)!=count or only(x for x in group if x.hit)!=m:
        return
    paths = routes(d,b.raw)
    centers = set()
    for a in arms:
        def lowered(x):
            h=paths.lowered.get(x.lane)
            return h and h[-2:]==("question","Break") and h[7:9]==a.span and paths.lane(x,a.span)
        member = only(x for x in group if lowered(x))
        if not member:
            return
        node = only(e for e in d.panel.iter() if e.get("data-rv-id")==member.id)
        if node is None or [node.get("data-tooltip-"+key) for key in ("text","brief")]!=want:
            return
        xy = only((c.get("cx"),c.get("cy")) for c in node.iter() if c.get("cx") and c.get("cy"))
        if not xy:
            return
        centers.add(xy)
    if len(centers)==1:
        return arms


def ordered_input(b,m):
    """Rebuild the Some → bool → bool chain from HIR and MIR. Match the
    input copy and the None return of each question independently."""
    from rv3_departures import routes
    from rv3_link_try import operator, alternatives
    from rv3_link_try_inputs import leaves
    from rv3_paths import backward
    from rv3_patterns import residual
    from rv3_question_paths import branches
    from rv3_transfers import using

    d, key = b.d, m.binding
    if (not key or key.body!=b.body or not m.hit or m.role!="dot"
            or m.line!=m.end or m.endpoints!=(m.handle,None)
            or key!=d.chosen.get(m.handle) or (key.start,key.stop) not in d.tokens[m.handle]
            or not m.words[0].startswith("When Rust matches Some, the first ")):
        return
    l = key.local
    name = column(b,l,m)
    if not name or name!=m.column or name!=b.root(l) or not b.v[l]["copy_type"]:
        return
    word = name+"?"
    expect = word.encode()
    arms = list(branches(b))
    route = routes(d,b.raw)
    def condition(test):
        span = test[:2]
        parts = []
        while len(parts)<4:
            op = only(x for x in d.hir["operation"] if x[4] == b.owner and x[-1]=="binary"
                      and x[6:8]==span and d.source[x[7]:x[10]].strip()==b"&&")
            if not op:
                break
            span = op[:2]
            parts.append(op[10:12])
        if (not 2<=len(parts)<=3 or any(d.source[slice(*p)]!=expect for p in parts)
                or not only(x for x in d.hir["leg"] if x[4]==b.owner and x[-1]=="if" and x[11:13]==span)):
            return
        result = []
        prev = None
        for p in parts:
            yes = only(a for a in arms if a.span==p and a.success)
            no = only(a for a in arms if a.span==p and not a.success)
            if (not yes or not no or yes.row!=m.line or no.row!=m.line or yes.call!=no.call
                    or yes.split!=no.split or yes.leg==no.leg or not route.lane(m,p)
                    or question_input(b,yes,b.blocks[yes.leg]["end"])!=(name,l)):
                return
            c,sent,maker = operator(b,yes.call)
            n = using(b,maker)
            typ = "std::option::Option<bool>"
            if (n is None or b.events[n]["k"]!="Copy" or not b.events[n]["copy_type"]
                    or b.events[n]["move_out"] or b.events[n]["type"]!=typ or b.events[sent]["type"]!=typ
                    or b.site(n)["line"]!=m.line):
                return
            here = b.events[n]["at"][0]
            if prev:
                split,leg = prev
                if not forced(b,leg,here) or backward(b,here,split)!=leg:
                    return
            else:
                start = only(x for x in outcomes(b,here) if x[:2]==("variant","Some")
                             and forced(b,x[3],here))
                if (not start or b.site(start[4])["macros"] or tuple(b.site(start[4])["callsite"])!=test[10:12]):
                    return
            good,bad,_ = alternatives(b,c)
            returned = residual(b,bad[0],c,"None")
            if not returned:
                return
            read,ret = returned[-2:]
            stop = b.events[ret]["at"][0]
            if (not leaves(b,c,ret,m) or b.site(ret)!=c.site or b.events[read]["k"]!="Move"
                    or not b.events[read]["move_out"] or b.events[ret]["place"]!=dict(local=0,projection=[])
                    or not b.events[ret]["type"].startswith("std::option::Option<")
                    or not forced(b,no.leg,stop) or backward(b,stop,no.split)!=no.leg):
                return
            legs = [direct_outcome(b,yes.leg,k) for k,j in b.blocks[yes.leg]["targets"] if not j]
            if (len(legs)!=2 or not all(x and x[0]=="bool" for x in legs)
                    or {x[1] for x in legs}!={False,True}):
                return
            prev = next((x[2],x[3]) for x in legs if x[1])
            result.append((n,yes.call,ret))
        if all(len(set(col))==len(parts) for col in zip(*result)):
            return result
    proof = only(t for x in d.hir["test"] if x[4]==b.owner and (t:=condition(x)))
    if not proof:
        return
    a = f"When Rust matches Some, the first {word} receives a copy of {name}. If it succeeds with true, the second {word} receives a copy of {name}."
    z = f"On Some, pass a copy of {name} to the first {word}. If it gives true, pass a copy of {name} to the second {word}."
    if len(proof)==3:
        a += f" If the second {word} succeeds with true, the third {word} receives a copy of {name}."
        z += f" If the second {word} gives true, pass a copy of {name} to the third {word}."
    which = "either" if len(proof)==2 else "any"
    a += f" If {which} {word} fails, the function returns None."
    z += f" If {which} fails, return None."
    if tuple(m.words)==(a,z):
        return proof


def condition_component(b,m):
    """Resolve the child field and its else lane. Re-prove the direct
    whole-value drop on false and the move of just this field on true."""
    key = m.binding
    if (not key or key.body != b.body or m.role != "dot" or not m.hit
            or m.line != m.end or m.endpoints != (m.handle,None)
            or key != b.d.chosen.get(m.handle)
            or column(b,key.local,m,field=True) != m.column):
        return
    sibling = only(x for x in b.d.marks if x.binding == key and x.role == "dot" and x.hit
                   and not x.lane and x.column == key.name and x.line == m.line == x.end)
    if not sibling:
        return
    result = let_outcomes(b,sibling,detailed=True)
    if not result or len(result[1]) != 1:
        return
    q = result[1][0][0]
    leg = only(x for x in b.d.hir["leg"] if x[4] == b.owner and x[-1] == "else"
               and x[2] == m.line and x[12] == q.span[1] and m.lane == f"{x[5]}.{x[6]}")
    moved = only(i for i in b.users[key.local] if b.events[i]["k"] == "Move"
                 and not b.blocks[b.events[i]["at"][0]]["cleanup"])
    if not leg or moved is None or not b.events[moved]["move_out"]:
        return
    field = only(f for f in b.d.hir["field"] if f[4] == b.owner and list(f[:2]) == b.site(moved)["span"]
                 and f[-1] in (0,1) and m.column == f"{key.name}.{f[-1]}"
                 and b.events[moved]["place"]["projection"] == [dict(field=f[-1])])
    if not field or (field[1]-1,field[1]) not in b.d.tokens[m.handle]:
        return
    head = "When "+b.d.source[slice(*q.span)].decode()+" is false, "
    if all(w == head+f"{m.column} {end} scope with {key.name}."
           for w,end in zip(m.words,("goes out of","leaves"),strict=True)):
        return result[0]


def condition_clause(s, m, d):
    """Give the new clauses a reading only on their proved drop target."""
    from rv3_words import clauses
    if (not m.binding or m.binding.body not in d.bodies or m.role != "dot"
            or not any(s in clauses(w) for w in m.words)):
        return
    b = Body(d,d.bodies[m.binding.body],[])
    if let_outcomes(b,m) or condition_component(b,m) or condition_failure(b,m):
        return "scope" if "scope" in s else "drop"
    if ordered_input(b,m):
        return "copy" if "copy" in s else "return"


def check_let_outcomes(d):
    chosen = [m for m in d.marks if m.role == "dot" and m.hit and any(
        re.match(r"(?:If \w+ is bound and the condition finishes without returning early, "
                 r"|When \w+\? is false, \w+(?:\.\d+)? (?:goes out of|leaves) scope\b)", w) for w in m.words)]
    chosen.extend(m for m in d.marks if m.hit and m.role=="dot" and m not in chosen and any(
        re.search(r"^(?:If (?:either |any of the three )\w+\? (?:operations )?returns early, "
                  r"|When the second \w+\? succeeds, |When Rust matches Some, the first \w+\? "
                  r"|On Some, pass a copy of \w+ to the first |When \? returns early on L\d+, .* If \w+ is bound and )",w)
        for w in m.words))
    bodies = {}
    for m in chosen:
        if m.binding and m.binding.body in d.bodies:
            if m.binding.body not in bodies:
                bodies[m.binding.body] = Body(d,d.bodies[m.binding.body],[])
            b = bodies[m.binding.body]
            if let_outcomes(b,m) or condition_component(b,m) or condition_failure(b,m) or ordered_input(b,m):
                d.stats["verified let condition effects"] += 1
                continue
        d.flag(m,"condition effects","missing checked drop or different branch",0)


def after_question(b, t):
    """Verify the two outcomes *after* one ?, keeping its third end separate.

    Truth screen only. Do not give the unconditional two-endpoint rule a
    third occurrence, or use this reading to close a missing event.
    """
    from rv3_question_paths import branches
    from rv3_departures import routes
    m = t.m
    key = m.binding
    if (not key or key.body != b.body or m.role != "dot" or m.lane or m.line != m.end
            or m.endpoints != (m.handle, None) or key != b.d.chosen.get(m.handle)
            or (key.start, key.stop) not in b.d.tokens[m.handle]):
        return
    l = key.local
    name = column(b, l, m)
    if not name or b.root(l) != key.name or not b.v[l].get("pattern"):
        return
    ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
    if (len(ends) != 3 or not all(endpoint(b, n) for n in ends)
            or any(b.site(n)["span"] != b.site(ends[0])["span"] for n in ends)):
        return
    if re.match(r"When (?:the second )?\w+\?(?: on L\d+)? succeeds, ",m.words[0]):
        return let_outcomes(b,m)
    # Recover the desugaring using HIR, Try::branch and its typed
    # discriminant, independent of the displayed order of the clauses.
    arms = list(branches(b))
    hidden = None
    if not arms and any(" finishes without returning early, " in s for s in m.words):
        hidden = expanded_question(b.d, b.raw)
        if not hidden or hidden.binding != (l,name) or not m.hit:
            return
        arms = hidden.branches
    yes = only(a for a in arms if a.success)
    no = only(a for a in arms if not a.success)
    if (not yes or not no or yes.call != no.call or yes.split != no.split
            or yes.span != no.span or yes.leg == no.leg
            or only(q[:2] for q in b.d.hir["question"] if q[4] == b.owner) != yes.span):
        return
    def on(n, branch):
        return any((k, leg) == (branch.split, branch.leg)
                   for _, _, k, leg, _ in outcomes(b, b.events[n]["at"][0]))
    failure = only(n for n in ends if on(n, no))
    normal = [n for n in ends if on(n, yes)]
    if (failure is None or len(normal) != 2 or failure in normal
            or any(written_row(b, n) != m.line for n in normal)):
        return
    source = only(routes(b.d, b.raw).origins(b.events[failure]["at"]))
    split = both(b, normal)
    if (not source or not source.residual or source.span != no.span
            or split is None or not forced(b, yes.leg, split)
            or not forced(b, no.leg, source.write[0])
            or not forced(b, source.write[0], b.events[failure]["at"][0])):
        return
    # The same pattern write must establish the displayed binding before
    # the question. Subsequent end sites are local to the selected arms.
    write = only(i for i in b.defs[l] if b.site(i)["span"] == b.v[l]["source"]["span"])
    if (write is None or b.events[write]["k"] != "Assignment" or b.events[write]["place"]["projection"]
            or not forced(b, b.events[write]["at"][0], yes.split)):
        return
    drops = [n for n in b.users[l] if b.events[n]["k"] == "DropSite" and not b.events[n]["replace"]
             and not b.blocks[b.events[n]["at"][0]]["cleanup"]]
    resource = b.v[l]["needs_drop"]
    if resource:
        if len(drops) != 3:
            return
        for n in ends:
            end = b.events[n]
            site = only(i for i in drops if b.events[i]["place"] == end["place"]
                        and b.events[i]["normal"] == end["at"] and b.site(i)["span"] == b.site(n)["span"])
            if site is None or single_runtime(b, site) is None:
                return
    elif drops:
        return
    if hidden:
        lead = f"When {hidden.name} finishes without returning early, {name}" + ENDING
        if (not resource or m.line != hidden.brace or tuple(source.write) != hidden.write or
                tuple(m.words) != (lead + " Its resource is dropped.", lead + " Resource dropped.")):
            return
        return normal
    for seq, effect in zip(t.words, ("Its resource is dropped.", "Resource dropped."), strict=True):
        index = only(i for i, (_, body) in enumerate(seq) if body.endswith(ENDING))
        if index is None or seq[index] != ("When ? succeeds, ", name + ENDING):
            return
        tail = seq[index+1:]
        if tail != ([("", effect)] if resource else []):
            return
    return normal


def inspect(d):
    check_let_outcomes(d)
    slots = [i for i, m in enumerate(d.marks)
             if any(ENDING in text or ("On each pass where " in text and text.count("scope") >= 2
                                       and PASS.search(text)) for text in m.words)]
    if not slots:
        return
    targets = {t.target: t for t in pointer_targets(d)}
    bodies = {}
    for slot in slots:
        t = targets.get(slot)
        if not t or not t.m.binding or t.m.binding.body not in d.bodies:
            d.flag(d.marks[slot], "unattached paired scope end", "no visible binding", 0)
            continue
        owner = t.m.binding.body
        if owner not in bodies:
            bodies[owner] = Body(d, d.bodies[owner], list(targets.values()))
        b = bodies[owner]
        if any(ENDING in text for text in t.m.words):
            failed = []
            if after_question(b, t):
                d.stats["paired scope ends after ?"] += 1
            elif receipt(b, t, failed):
                d.stats["paired scope ends"] += 1
            else:
                for j in failed or [0, 1]:
                    d.flag(t.m, "paired scope end", "missing common outcome or different binding", j)
        else:
            expected = loop_exits(b, t)
            for mode, seq in enumerate(t.words):
                if not expected or seq != expected[mode]:
                    d.flag(t.m, "loop scope outcome", expected, mode)
                else:
                    d.stats["loop call and scope end"] += 1
