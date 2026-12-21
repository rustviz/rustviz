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


def shared_guard_binding(b, m, key):
    """A reused axis can be exact on the guard row alone. Verify the HIR
    definition, its unique guard view, and the actual scope-ending slot.
    The usual proof of both normal paths is still required.
    """
    from rv3_guard_positions import identity
    if (m.handle in b.d.chosen or key!=getattr(b.d,"shared",{}).get((m.handle,m.line))
            or not m.symbols[0] or m.symbols[1] or b.d.symbol_handles.get(m.symbols[0])!=m.handle
            or not m.id.startswith(m.symbols[0]+"@L")
            or key.line!=m.line or key!=b.binding(m,m.handle)
            or not b.v[key.local]["immutable_ref"] or b.v[key.local]["guard_ref"]
            or column(b,key.local,m)!=f"{m.column}(L{key.line})"):
        return False
    candidates=[]
    for n in b.kind["GuardView"]:
        proof=identity(b,n)
        if not proof:
            continue
        issue,_,g,name=proof
        if (name==key.name and g[7]<=key.start<key.stop<=g[8]
                and written_row(b,n)==key.line
                and b.events[issue]["place"]=={"local":key.local,"projection":[]}):
            candidates.append(n)
    return len(candidates)==1


def evidence(b, m):
    key = m.binding
    if (not key or key.body != b.body or m.role not in ("dot", "call") or m.lane
            or m.endpoints != (m.handle, None) or m.line != m.end
            or (key.start, key.stop) not in b.d.tokens[m.handle]
            or (key != b.d.chosen.get(m.handle) and not shared_guard_binding(b, m, key))):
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
    if "!(" in s and m.role in ("dot","fn"):
        from rv3_words import clauses
        if any(s in clauses(w) for w in m.words) and only(
                result for raw in sources if (result := expanded_ends(Body(d,raw,[]),m))):
            if m.role=="fn":
                return "return"
            if "copy of " in s:
                return "copy"
            return "scope" if "scope" in s else "store"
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


def body_operator(b, leg, term, arms, start, paths, end, source):
    """Two writes may converge at one destructor. Require exactly the
    two actual continuations, both distinct and without a bypass."""
    from rv3_paths import backward
    d = b.d
    owner = only(t for t in d.hir["body"] if t[4] == b.owner)
    init = only(t for t in d.hir["initializer"] if t[4] == b.owner and t[:2] == term)
    yes = only(a for a in arms if a.span == term and a.success)
    no = only(a for a in arms if a.span == term and not a.success)
    if (not owner or not init or not yes or not no or yes.leg == no.leg
            or yes.call != no.call or yes.split != no.split
            or leg[7:11] not in d.hir["tail"]
            or not owner[0] < leg[7] < leg[8] < owner[1]
            or any(owner[0] < x[0] < leg[7] < leg[8] < x[1] < owner[1] for x in d.hir["block"])
            or only(t for t in d.hir["stmt"] if owner[0] < t[0] < t[1] < owner[1]) != init[6:10]
            or not leg[0] < init[6] < init[7] < leg[1]
            or not forced(b,start,b.events[yes.call]["at"][0])):
        return
    writes = [p.write[0] for p in paths]
    dep = only(p for p in paths if p.span == term)
    if (not dep or len(set(writes)) != 2 or backward(b,dep.write[0],no.split) != no.leg
            or not forced(b,no.leg,dep.write[0]) or len(source.prev[end]) != 2):
        return
    for k in writes:
        via = only(t for t in source.prev[end] if source.prev[t] == {k})
        if (via is None or b.blocks[k].get("lang") != "FromResidual"
                or b.blocks[via]["targets"] != [[end,0]] or not forced(b,k,via)):
            return
    return yes,no


def consumed_before_end(b, start, site, movement, prev):
    """Follow the one moved argument into std::mem::drop. A later
    StorageDead alone would not distinguish a destructor from a skip."""
    from rv3_contact import resolved_use
    from rv3_transfers import noncopy, using
    root = site["place"]
    k = site["at"][0]
    i = only(b.peers(movement["at"],"Assignment"))
    call = b.blocks[start]["end"]
    arg = only(b.peers(call,("Copy","Move")))
    op = only(b.peers(call,"CallResult"))
    if (not noncopy(movement) or movement["place"] != root or movement["at"][0] != start
            or i is None or arg is None or op is None or b.definition(arg) != i
            or not noncopy(b.events[arg]) or b.events[arg]["ordinal"] != 1
            or b.events[arg]["op"] != "Call" or b.events[op]["arity"] != 1
            or b.blocks[start].get("callee") != "std::mem::drop"
            or b.events[op]["callee"] != "std::mem::drop" or b.events[op]["successor"] != [k,0]
            or not forced(b,start,k) or prev[k] != {start} or b.site(op)["macros"]):
        return
    read = using(b,i)
    app = only(t for t in b.d.hir["application"] if t[4] == b.owner and t[-2:] == (1,"call")
               and list(t[:2]) == b.site(op)["span"])
    if (read is None or b.events[read] != movement or b.site(read)["macros"] or not app
            or not resolved_use(b,root["local"],b.site(read)["span"],True)
            or not only(t for t in b.d.hir["argument"] if t[4:6] == app[4:6]
                        and t[6] == 0 and list(t[:2]) == b.site(read)["span"])):
        return
    return (site["tracked"] and site["glue"] and not site["drop_live"]
            and root in site["absent"] and not site["initialized"] and site["arrivals"]
            and all(x["absent"] and not x["any"] for x in site["arrivals"])
            and not any(x["at"] == site["at"] and not x["cleanup"]
                        for x in b.raw["runtime"] + b.raw["runtime_graph"]))


def guarded_fields(b, start, site, moves, name, boolean, prev):
    """Check which member moved on *each* switch edge, then follow
    both live fields into the guarded, elaborated destruction graph."""
    from rv3_contact import resolved_use
    from rv3_destruction import verify_retained
    from rv3_transfers import noncopy, using

    d, local = b.d, site["place"]["local"]
    def field(n):
        return dict(local=local,projection=[dict(field=n)])

    def member(i,n):
        span = b.site(i)["span"]
        return (not b.site(i)["macros"] and b.events[i]["place"] == field(n)
                and only(t for t in d.hir["field"] if t[4] == b.owner and list(t[:2]) == span
                         and t[-1] == n and resolved_use(b,local,list(t[6:8]),True)))

    call = b.blocks[start]["end"]
    op = only(b.peers(call,"CallResult"))
    arg = only(b.peers(call,("Copy","Move")))
    if (op is None or arg is None or b.events[arg]["op"] != "Call"
            or b.events[arg]["ordinal"] != 1 or b.site(op)["macros"]):
        return
    result = b.events[op]
    maker = b.definition(arg)
    test = tuple(b.site(op)["span"])
    app = only(t for t in d.hir["application"] if t[4] == b.owner and t[:2] == test
               and t[-2:] == (1,"method"))
    gate = boolean(test)
    if (not gate or not app or maker is None or b.events[maker]["op"] != "Ref"
            or result["arity"] != 1 or result["type"] != "bool"
            or result["callee"] != "std::string::String::is_empty"
            or b.blocks[start].get("callee") != result["callee"]
            or d.source[slice(*test)] != f"{name}.0.is_empty()".encode()):
        return
    switch, legs = gate
    loan = only(b.peers(b.events[maker]["at"],"Borrow"))
    selector = only(b.peers(switch,("Copy","Move")))
    if (loan is None or not member(loan,0) or b.events[loan]["kind"] != "Shared"
            or b.events[loan]["store"] != b.events[arg]["place"]
            or not only(t for t in d.hir["argument"] if t[4:6] == app[4:6] and t[6] == 0
                        and list(t[:2]) == b.site(loan)["span"])
            or selector is None or b.definition(selector) != op or result["successor"] != switch
            or not forced(b,start,switch[0]) or not only(j for j in b.peers(call,"LoanEnd",field(0))
                if b.events[j]["loan"] == b.events[loan]["loan"] and b.events[j]["successor"] == switch
                and not b.events[j]["imaginary"])):
        return

    graph = {x["bb"]:x for x in b.raw["runtime_graph"]}
    runs = [x for x in b.raw["runtime"] if x["at"] == site["at"] and not x["cleanup"]]
    if (len(runs) != 2 or any(not x["guard"] or x["variant_gate"] for x in runs)
            or len({x["guard"]["flag"] for x in runs}) != 2
            or not site["tracked"] or not site["glue"] or not site["drop_live"]):
        return
    end = site["at"][0]
    incoming = set()
    for flag,k in legs.items():
        n = int(flag)
        arm = only(t for t in d.hir["leg"] if t[4] == b.owner and t[11:13] == test
                   and t[-1] == ("if" if flag else "else"))
        move = only(x for x in moves if x["at"][0] == k and noncopy(x))
        if (not arm or not move or prev[k] != {switch[0]} or not forced(b,k,end)
                or not only(x for x in runs if verify_retained(b,site,x,graph) == field(1-n))):
            return
        write = only(b.peers(move["at"],"Assignment"))
        read = None if write is None else using(b,write)
        if (read is None or b.events[read] != move or not member(read,n)
                or not arm[0] < b.site(read)["span"][0] < b.site(read)["span"][1] < arm[1]):
            return
        ret = only(i for i in b.defs[0] if b.events[i]["k"] == "Assignment"
                   and b.events[i]["op"] == "Aggregate" and b.events[i]["at"][0] == k)
        value = None if ret is None else only(b.peers(b.events[ret]["at"],"Move"))
        via = only(t for t in prev[end] if prev[t] == {k})
        if value is None or b.definition(value) != write or via is None:
            return
        incoming.add(via)
        arrivals = [x for x in site["arrivals"] if x["via"][-2:] == [via,end]]
        if not any(x["via"] == [k,via,end] for x in arrivals):
            return
        for x in arrivals:
            if (x["absent"] or x["whole"] or not x["root"] or len(x["parts"]) != 2
                    or any(dict(place=field(j),init=j!=n,absent=j==n) not in x["parts"] for j in (0,1))):
                return
    return len(incoming) == 2 and incoming == prev[end]


def field_readings(name, word, effects):
    return tuple(f"When {word} is false, {name} goes out of scope. {effect} "
                 f"When {word} is true, Rust checks which fields {name} still holds. "
                 f"If {name}.0.is_empty() is true, {name}.1 {moved} {name}.0{suffix}. "
                 f"If it is false, {name}.0 {moved} {name}.1{suffix}. Then {name} {end} scope."
                 for effect,moved,suffix,end in zip(effects,
                     ("was moved out, so Rust drops only","moved out and"),(""," is dropped"),
                     ("goes out of","leaves"),strict=True))


def let_outcomes(b, m, *, detailed=False):
    found = condition_reading(b,m)
    if found and found.words == tuple(m.words):
        return (found.normal,found.evidence) if detailed else found.normal


def condition_reading(b, m):
    """Read every ordinary outcome and each early return independently.
    Recover individual ? operations by HIR span and typed control flow.
    The last two drop sites need not have the same destructor.
    """
    from rv3_departures import routes
    from rv3_destruction import verify_retained
    from rv3_paths import backward
    from rv3_question_paths import branches, spelling

    from types import SimpleNamespace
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
    following = None
    if (not copy and len(prior) == 1 and len(here) == len(parts) == 2
            and leg[0] < prior[0][0] < prior[0][1] < leg[1]):
        following = prior.pop()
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
        if i is None or b.events[i]["replace"]:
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
            shared = following and term == here[-1]
            x = only((n,dep) for n in ends if len(paths[n]) == (2 if shared else 1) for dep in paths[n]
                     if dep and dep.residual and dep.span == term)
            if not x:
                return
            n, dep = x
            check = dep.write[0] if shared else block(n)
            if (not forced(b,no.leg,dep.write[0]) or not forced(b,dep.write[0],block(drops[n]))
                    or backward(b,check,no.split) != no.leg or not copy and
                    (not b.events[drops[n]]["drop_live"] or single_runtime(b,drops[n]) is None)):
                return
            if shared and not all(x and x.residual for x in paths[n]):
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
    kind = None
    if following:
        merged = only(n for n in early if len(paths[n]) == 2)
        if merged is None or inputs[0] != inputs[1]:
            return
        later = body_operator(b,leg,following,all_arms,start[0],paths[merged],block(drops[merged]),source)
        other = later and question_input(b,later[0])
        if not other or other[0] == inputs[0][0]:
            return
        start = (later[0].leg,0)
        kind = "body"
    accepted = only(n for n in normal if forced(b,start[0],block(drops[n])))
    if (accepted is None or accepted == rejection or len(early) != len(here)
            or not copy and (not b.events[drops[rejection]]["drop_live"]
                             or single_runtime(b,drops[rejection]) is None)):
        return
    if copy:
        [(yes,no)] = evidence
        line = only(i for i,p in d.physical.items() if p == no.row)
        if line is None or yes.row!=no.row:
            return
        condition = f"If {name} is bound and the condition finishes without returning early, {name} goes out of scope."
        expected = [f"When ? returns early on L{line}, {name} {verb} scope. "+condition
                    for verb in ("goes out of","leaves")]
        return SimpleNamespace(words=tuple(expected),normal=normal,evidence=evidence,kind=None)
    positive = drops[accepted]
    direct = single_runtime(b,positive)
    root = dict(local=l,projection=[])
    moved = [b.events[i] for i in b.users[l] if b.events[i]["k"] == "Move"
             and not b.blocks[block(i)]["cleanup"]]
    effects = ("Its resource is dropped.","Resource dropped.")
    event = b.events[positive]
    if not event["drop_live"]:
        if (following or prior or direct is not None or len(moved) != 1 or len(parts) != 2
                or len(here) == 2 and inputs[0] != inputs[1]
                or not consumed_before_end(b,start[0],event,moved[0],source.prev)):
            return
        kind = "spent"
        readings = tuple(f"If {name} is bound and the condition is false, {name} goes out of scope. {why} "
                         f"When the condition is true, {name} goes out of scope." for why in effects)
    elif direct is not None:
        if moved:
            return
        if following:
            if backward(b,block(positive),later[0].split) != later[0].leg:
                return
            head = f"If {name} is bound and the function reaches the end without returning early, {name} goes out of scope."
        elif prior:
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
    elif len(moved) == 2:
        if (prior or len(parts) != 1 or var["ty"] != "(std::string::String, std::string::String)"
                or not guarded_fields(b,start[0],event,moved,name,boolean,source.prev)):
            return
        kind = "guard"
        readings = field_readings(name,words[0],effects)
    else:
        combined = len(parts) == len(here) == 2 and inputs[0] != inputs[1]
        if (prior or following or len(parts) != 1 and not combined
                or len(moved) != 1 or not moved[0]["move_out"]):
            return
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
            if combined or consumed != root or run["place"] != root:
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
        negative,positive = f"When {words[0]} is false",f"When {words[0]} is true"
        if combined:
            kind = "partial"
            negative,positive = f"If {name} is bound and the condition is false","When the condition is true"
        readings = tuple(f"{negative}, {name} goes out of scope. {why} "
                         f"{positive}, {detail} Then {name} {end} scope."
                         for why, detail, end in zip(effects,action,("goes out of","leaves"),strict=True))
    return SimpleNamespace(words=readings,normal=normal,evidence=evidence,kind=kind)


def body_failure(b, m, prefix=None):
    """Distinguish the failed operand on a lowered Break lane from
    the one that shares a mark with the original Some binding."""
    from rv3_contact import resolved_use
    from rv3_departures import routes
    from rv3_transfers import noncopy, payload, using
    d, key = b.d, m.binding
    if (not key or key.body != b.body or m.role != "dot" or not m.hit
            or m.endpoints != (m.handle,None) or m.line != m.end or m.line != key.line
            or key != d.chosen.get(m.handle) or m.column != key.name):
        return
    brace = only(x for x in d.marks if x.hit and x.role == "dot" and not x.lane
                 and x.binding == key and x.handle == m.handle and x.column == key.name
                 and x.words[0].startswith(f"If {key.name} is bound and the function reaches "))
    if not brace:
        return
    match = condition_reading(b,brace)
    if not match or match.kind != "body" or tuple(brace.words) != match.words:
        return
    (_,first),(_,second) = match.evidence
    if first.row != m.line or second.row != m.line or first.span[1] >= second.span[0]:
        return
    paths = routes(d,b.raw)
    def selected(x):
        h = paths.lowered.get(x.lane)
        return h and h[-2:] == ("question","Break") and h[7:9] == first.span and paths.lane(x,first.span)
    pair = [x for x in d.marks if x.role == "dot" and x.binding == key and x.column == key.name
            and x.line == x.end == m.line and x.endpoints == m.endpoints and x.handle == m.handle]
    if (len(pair) != 2 or not all(x.hit for x in pair) or only(x for x in pair if selected(x)) is None
            or only(x for x in pair if not x.lane) is None):
        return
    assign = only(b.defs[key.local])
    read = using(b,assign)
    if read is None or not noncopy(b.events[read]):
        return
    selection = payload(b,read)
    source = b.events[read]["place"]["local"]
    named = b.root(source)
    test = only(t for t in d.hir["test"] if t[4] == b.owner
                and list(t[6:8]) == b.v[key.local]["pattern"]["callsite"])
    if (not named or not test or not resolved_use(b,source,list(test[10:12]),True)
            or not selection or selection[0][:2] != ("variant","Some")
            or selection[1] != 0 or selection[3:] != (0,[])
            or b.v[source]["ty"] != "std::option::Option<std::string::String>"
            or b.events[read]["type"] != "std::string::String"):
        return
    result = None
    for target in pair:
        arm,order = (first,"first") if target.lane else (second,"second")
        operand = d.source[slice(*arm.span)].decode()
        head = f"When the {order} {operand} fails, "
        words = [(f"When Rust matches Some, {key.name} {verb} a String moved from the String in {named}. "
                  if arm == second else "") + head + f"{key.name} goes out of scope. {effect}"
                 for verb,effect in (("now holds","Its resource is dropped."),("gets","Resource dropped."))]
        node = only(x for x in d.panel.iter() if x.get("data-rv-id") == target.id)
        if (list(target.words) != words or node is None
                or [node.get("data-tooltip-"+s) for s in ("text","brief")] != words):
            return
        if target == m and prefix in (None,head):
            result = arm
    return result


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
    if word == name+" goes out of scope." and re.fullmatch(r"When the (?:first|second|third) \w+\? fails, ",prefix):
        return body_failure(b,m,prefix) or separate_failures(b,m,prefix)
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


def separate_failures(b, m, prefix=None):
    """Recover the ordinal from source spans, then bind it to the lowered
    residual lane and to a physically separate, reachable circle. Check
    every other residual as well, even when both operands are identical."""
    from rv3_departures import routes
    d, key = b.d, m.binding
    if (not key or not m.hit or key.body != b.body or m.role != "dot"
            or not m.lane or m.line != m.end or m.endpoints != (m.handle, None)
            or d.chosen.get(m.handle) != key or m.column != key.name):
        return
    brace = only(x for x in d.marks if x.hit and not x.lane and x.role == "dot"
                 and x.binding == key and x.handle == m.handle
                 and x.words[0].startswith(f"If {key.name} is bound and "))
    if not brace:
        return
    result = let_outcomes(b, brace, detailed=True)
    if not result or len(result[1]) not in (2, 3):
        return
    arms = [a for _,a in result[1]]
    operand = d.source[slice(*arms[0].span)].decode()
    if (not operand.endswith("?") or any(a.row != m.line or a.success
            or d.source[slice(*a.span)].decode() != operand for a in arms)
            or any(x.span[1] >= y.span[0] for x,y in zip(arms,arms[1:]))):
        return
    paths = routes(d,b.raw)
    group = [x for x in d.marks if x.role == "dot" and x.lane and x.binding == key
             and x.handle == m.handle and x.column == key.name and x.line == x.end == m.line
             and x.endpoints == m.endpoints]
    if len(group) != len(arms) or not all(x.hit for x in group):
        return
    answer, centers = None, set()
    for arm, order in zip(arms, ("first","second","third")):
        def lowered(x):
            h = paths.lowered.get(x.lane)
            return (h and h[-2:] == ("question","Break") and h[7:9] == arm.span
                    and paths.lane(x,arm.span))
        target = only(x for x in group if lowered(x))
        if not target:
            return
        head = f"When the {order} {operand} fails, "
        want = [head + f"{key.name} goes out of scope. " + suffix
                for suffix in ("Its resource is dropped.", "Resource dropped.")]
        node = only(e for e in d.panel.iter() if e.get("data-rv-id") == target.id)
        if (node is None or list(target.words) != want
                or [node.get("data-tooltip-"+s) for s in ("text","brief")] != want):
            return
        xy = only((e.get("cx"),e.get("cy")) for e in node.iter() if e.get("cx") and e.get("cy"))
        if not xy or xy in centers:
            return
        centers.add(xy)
        if m == target and prefix in (None, head):
            answer = arm
    return answer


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
    """Resolve the child field and its rejected condition. Check the direct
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
    if not result or len(result[1]) not in (1,2):
        return
    q = result[1][-1][0]
    leg = only(x for x in b.d.hir["leg"] if x[4] == b.owner and x[-1] == "else"
               and x[2] == m.line and x[12] == q.span[1]
               and (m.lane == f"{x[5]}.{x[6]}" if len(result[1]) == 1 else not m.lane))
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
    if len(result[1]) == 2:
        head = f"If {key.name} is bound and the condition is false, "
    if all(w == head+f"{m.column} {end} scope with {key.name}."
           for w,end in zip(m.words,("goes out of","leaves"),strict=True)):
        return result[0]


def expanded_effect(b, m):
    """Prove a common effect after one invocation, even when it contains
    two returns or two operators. Do not consult the product's routes.
    Inspect both sides of each actual test, starting at the Some move.
    """
    d = b.d
    key = m.binding
    arrow = m.role == "fn"
    if not m.hit or m.lane or m.line != m.end:
        return
    if not arrow and (not key or key.body != b.body or m.role != "dot"
            or m.endpoints != (m.handle, None) or key != d.chosen.get(m.handle)
            or (key.start,key.stop) not in d.tokens[m.handle] or m.column != key.name
            or b.root(key.local) != key.name):
        return
    questions = [q for q in d.hir["question"] if q[4] == b.owner]
    if len(questions) not in (1,2):
        return
    a,z,row,last,_ = questions[-1]
    name = d.source[a:z].decode()
    written = re.fullmatch(r"(\w+)!\([\w.()]+\)",name)
    if not written or row != last or len(name) > 42:
        return
    prior = [q for q in questions if q[:2] != (a,z)]
    calls = len(questions) - len(prior)
    if prior and (prior[0][2] >= row or d.source[slice(*prior[0][:2])].decode() != name):
        return
    leg = only(q for q in d.hir["leg"] if q[4] == b.owner and q[-1] == "if" and q[11] < a < z <= q[12])
    if not leg:
        return
    test = only(q for q in d.hir["test"] if q[4] == b.owner and q[0] == leg[11] and q[1] < a)
    if (not test or d.source[test[1]:a].strip() != b"&&" or test[2] != row
            or prior and prior[0][1] > test[0]):
        return
    term = only(op for op in d.hir["operation"] if op[-1]=="binary" and op[4]==b.owner
                and op[6:8] == test[:2] and op[10] == a and op[11] >= z)
    if not term or term[11] > leg[12]:
        return
    def root(l):
        return dict(local=l,projection=[])
    def slot(span):
        return only((l,n["name"]) for l,v in enumerate(b.v) for n in v.get("names",[])
                    if not n["place"]["projection"] and span[0] <= n["source"]["callsite"][0]
                    < n["source"]["callsite"][1] <= span[1])
    source = only(u for u in d.hir["use"] if u[4] == b.owner and u[:2] == test[10:12])
    origin = source and slot(source[5:7])
    item = slot(test[6:8])
    if not origin or not item:
        return
    owner,parameter = origin
    s,subject = item
    if (not b.v[owner]["arg"] or b.v[owner]["ty"] != "std::option::Option<std::string::String>"
            or b.v[s]["arg"] or b.v[s]["ty"] != "std::string::String" or not b.v[s]["needs_drop"]
            or not b.v[s].get("pattern") or tuple(b.v[s]["pattern"]["callsite"]) != test[6:8]):
        return
    e = b.events
    payload = dict(local=owner,projection=[dict(downcast=1),dict(field=0)])
    bind = only(b.defs[s])
    move = only(i for i in b.users[owner] if e[i]["k"] == "Move")
    disc = only(i for i in b.kind["Assignment"] if e[i].get("input") == root(owner)
                and e[i]["op"] == "Discriminant")
    if (bind is None or move is None or disc is None or b.defs[owner]
            or e[bind]["k"] != "Assignment" or e[bind]["op"] != "Use" or e[bind]["place"] != root(s)
            or e[move]["place"] != payload or not e[move]["move_out"] or e[move]["copy_type"]
            or e[move]["at"] != e[bind]["at"] or b.site(bind)["callsite"] != b.v[s]["source"]["callsite"]):
        return
    enter = e[bind]["at"][0]
    switch = e[disc]["at"][0]
    sel = b.blocks[switch]
    if (sel.get("tested") != e[disc]["place"] or not sel.get("switch")
            or sorted((v["name"],v["tag"],v["index"],v["arity"]) for v in e[disc]["variants"])
            != [("None","0",0,0),("Some","1",1,1)]
            or len(sel["switch"]) != 1 or sel["switch"][0][0] != "1"
            or sel["otherwise"] == sel["switch"][0][1] or [sel["switch"][0][1],0] not in sel["targets"]
            or not forced(b,sel["switch"][0][1],enter)):
        return
    from rv3_link_branch_ends import decision
    def at(k):
        return b.sites["bb%d[%d]" % tuple(b.blocks[k]["end"])]
    def invocation(site):
        return (site["callsite"] == [a,z] and site["macros"]
                and site["macros"][-1][1] == written[1])
    def operator(k, which, span):
        block = b.blocks[k]
        site = at(k)
        if (not block["real"] or block["cleanup"] or block.get("lang") != which
                or tuple(site["callsite"]) != span or not site["macros"]
                or site["macros"][-1][1] != written[1] or "Desugaring(QuestionMark)" not in site["lowering"]):
            return
        n = only(b.peers(block["end"],"CallResult"))
        op = n is not None and call(b,n)
        if (not op or op.result != n or set(op.args) != {1} or e[n]["fields"]
                or e[n]["arity"] != 1 or not e[n]["successor"] or e[n]["place"]["projection"]):
            return
        if which == "TryBranch":
            if (block["callee"] != "std::ops::Try::branch" or not block["method"]
                    or not e[n]["type"].startswith("std::ops::ControlFlow<")):
                return
        elif not block["callee"].endswith("FromResidual::from_residual") or e[n]["place"] != root(0):
            return
        return n
    starts = [k for k,bb in enumerate(b.blocks)
              if bb["real"] and not bb["cleanup"] and bb.get("lang") == "TryBranch"]
    if len(starts) != len(questions):
        return
    if prior:
        before = only(k for k in starts if operator(k,"TryBranch",prior[0][:2]) is not None)
        if before is None or before == switch or not forced(b,0,before):
            return
        earlier = operator(before,"TryBranch",prior[0][:2])
        if earlier is None:
            return
        # The success of the previous invocation must precede the let.
        if not any(x[:2] == ("variant","Continue") and x[2] == e[earlier]["successor"][0]
                   for x in outcomes(b,switch)):
            return
        # The earlier return must be the Break sibling of the actual
        # Continue arm leading into the option test. A shared spelling on
        # two rows does not identify the earlier invocation.
        decision_bb = e[earlier]["successor"][0]
        options = b.blocks[decision_bb].get("switch")
        if not options or len(options) != 2:
            return
        labels = {}
        for tag,to in options:
            branch = decision(b,decision_bb,to)
            if not branch or branch[0][0] != "variant" or branch[0][1] in labels:
                return
            disc_event = e[branch[0][4]]
            if (disc_event.get("input") != e[earlier]["place"] or not b.reaches(earlier,branch[0][4])
                    or disc_event["at"][0] != decision_bb
                    or disc_event["at"][1] >= b.blocks[decision_bb]["end"][1]
                    or sorted((v["name"],v["tag"],v["index"],v["arity"]) for v in disc_event["variants"])
                    != [("Break","1",1,1),("Continue","0",0,1)]):
                return
            labels[branch[0][1]] = (tag,to)
        if (set(labels) != {"Continue","Break"} or labels["Continue"][0] != "0"
                or labels["Break"][0] != "1" or labels["Continue"][1] == labels["Break"][1]
                or not forced(b,labels["Continue"][1],switch)):
            return
        prior_returns = [i for i in b.defs[0]
                         if tuple(b.site(i)["callsite"]) == prior[0][:2]]
        previous = only(prior_returns)
        if previous is None:
            return
        block = e[previous]["at"][0]
        if (operator(block,"FromResidual",prior[0][:2]) != previous
                or not forced(b,labels["Break"][1],block)
                or at(block)["macros"] != at(before)["macros"]
                or at(block)["span"] != at(before)["span"]
                or sum(q[:2] == prior[0][:2] for q in d.hir["return"]) != 1):
            return
        starts.remove(before)
    live = [i for i in b.users[s] if e[i]["k"] == "DropSite"]
    stops = [i for i in b.users[s] if e[i]["k"] == "ScopeEnd"]
    if (len(live) not in (3,4) or len(stops) != len(live)
            or any(e[i]["place"] != root(s) or single_runtime(b,i) is None for i in live)
            or any(e[i]["place"] != root(s) or not endpoint(b,i) for i in stops)
            or {tuple(e[i]["normal"]) for i in live} != {tuple(e[i]["at"]) for i in stops}
            or any(b.site(i)["line"] != leg[3] or b.site(i)["macros"] or b.source(i) != "}" for i in stops+live)):
        return
    # Decode each real variant edge using the defining assignment and
    # ControlFlow return slot. An invalid discriminant isn't a third case.
    breaks = {}
    for k in starts:
        n = operator(k,"TryBranch",(a,z))
        if n is None or not invocation(at(k)):
            return
        split = e[n]["successor"][0]
        bb = b.blocks[split]
        if not bb.get("switch") or len(bb["switch"]) != 2:
            return
        values = set()
        for tag,to in bb["switch"]:
            choice = decision(b,split,to)
            if not choice or choice[0][0] != "variant" or choice[0][1] not in ("Continue","Break"):
                return
            read = e[choice[0][4]]
            if (read.get("input") != e[n]["place"] or read["at"][0] != split
                    or read["at"][1] >= bb["end"][1] or not b.reaches(n,choice[0][4])
                    or sorted((v["name"],v["tag"],v["index"],v["arity"]) for v in read["variants"])
                    != [("Break","1",1,1),("Continue","0",0,1)]):
                return
            values.add((choice[0][1],tag))
            if choice[0][1] == "Break":
                breaks[split,to] = k
        if values != {("Break","1"),("Continue","0")}:
            return
    # The active question and its residual are tracked separately.
    # Count a shared end once but require a return write for each way in.
    pending = [(enter,(),None,None)]
    complete = []
    exits = [n for n in b.defs[0] if invocation(b.site(n))]
    writes = {e[n]["at"][0]:n for n in exits}
    if len(writes) != len(exits):
        return
    seen = set()
    while pending:
        k,path,failed,write = pending.pop()
        bb = b.blocks[k]
        if k in path or len(path) >= 96 or len(complete)+len(pending) >= 5 or not bb["real"] or bb["cleanup"]:
            return
        path += (k,)
        if k in writes:
            n = writes[k]
            if write is not None:
                return
            if failed is not None:
                if (operator(k,"FromResidual",(a,z)) != n
                        or at(k)["span"] != at(failed)["span"] or at(k)["macros"] != at(failed)["macros"]):
                    return
                failed = None
            elif e[n]["k"] != "Assignment" or e[n]["place"] != root(0) or e[n]["op"] != "Aggregate":
                return
            write = n
        drop = only(i for i in live if e[i]["at"] == bb["end"])
        if drop is not None:
            if failed is not None or (write is None and not any(x in path for x in starts)):
                return
            complete.append((drop,write,path))
            continue
        dest = [child for child,j in bb["targets"] if not b.blocks[child]["cleanup"]
                and not j and child not in bb.get("invalid",())]
        if len(dest) == 1 and not bb.get("switch"):
            pending.append((dest[0],path,failed,write))
            continue
        if (len(set(dest)) != 2 or len(dest) != 2 or k in seen or failed is not None or write is not None
                or not leg[11] <= at(k)["callsite"][0] <= at(k)["callsite"][1] <= leg[12]):
            return
        seen.add(k)
        choices = [direct_outcome(b,k,t) for t in dest]
        if not all(choices):
            return
        if {x[:2] for x in choices} == {("variant","Continue"),("variant","Break")}:
            if not any((k,t) in breaks for t in dest):
                return
        elif {x[:2] for x in choices} != {("bool",False),("bool",True)}:
            return
        pending.extend((t,path,breaks.get((k,t)),None) for t in dest)
    early = [(n,w) for n,w,_ in complete if w is not None]
    normal = {n for n,w,_ in complete if w is None}
    ends = {n for n,w in early}
    if (not 3 <= len(complete) <= 5 or len(normal) != 2 or normal & ends or normal | ends != set(live)
            or len(early) not in (1,2) or len(writes) != len(early) or set(writes.values()) != {w for _,w in early}
            or len(early) != sum(x[:2] == (a,z) for x in d.hir["return"])
            or len(breaks) != calls or len(seen)+1 != len(complete)):
        return
    effect = ("Its resource is dropped.", "Resource dropped.")
    # All hidden ? arms in this invocation lead to actual residual
    # writes. A separate explicit return has no result arrow here.
    returned = [n for n in exits if e[n]["k"] == "CallResult"]
    if len(returned) != calls:
        return
    if prior:
        begin = only(x for x,y in d.physical.items() if y == prior[0][2])
        end = only(x for x,y in d.physical.items() if y == row)
        if not begin or not end or begin >= end or len(complete) != 3 or calls != 1:
            return
        if not arrow and key.local == s and m.line == row:
            expect = tuple(f"When {name} on L{begin} succeeds and Rust matches Some, "
                           f"{subject} {verb} a String moved from the String in {parameter}. "
                           f"When {name} on L{end} returns early, {subject} goes out of scope. {suffix}"
                           for verb,suffix in zip(("now holds","gets"),effect,strict=True))
            return sorted(ends),expect
    if arrow or key.local not in (owner,s):
        if m.line != row or not (prior or len(early) == 2):
            return
        if arrow:
            if (m.symbols != ("↩","") or m.handle is not None or m.column or m.binding or m.endpoints != (None,None)
                    or not m.id.startswith("↩@L") or ":fn:output" not in m.id):
                return
        elif prior:
            return
        # Put the operators in execution order by dominance, and prove
        # the argument of each from the original Copy and resolved use.
        evidence = []
        operand = None
        ordered = list(starts)
        if len(starts) == 2:
            left = only(k for k in starts if forced(b,enter,k))
            if left is None:
                return
            ordered = [left,next(k for k in starts if k != left)]
        for k in ordered:
            n = operator(k,"TryBranch",(a,z))
            if n is None:
                return
            arg = only(b.peers(b.blocks[k]["end"],"Move"))
            if arg is None or e[arg]["place"]["projection"] or e[arg]["op"] != "Call":
                return
            carrier = e[arg]["place"]["local"]
            copied = only(b.defs[carrier])
            if (copied is None or not b.reaches(copied,arg) or e[copied]["k"] != "Assignment"
                    or e[copied]["op"] != "Use" or e[copied]["at"] != [k,b.blocks[k]["end"][1]-1]):
                return
            take = only(b.peers(e[copied]["at"],"Copy"))
            if take is None:
                return
            item_arg = e[take]["place"]["local"]
            var = b.v[item_arg]
            value = b.root(item_arg)
            where = tuple(b.site(take)["callsite"])
            uses = {slot(u[5:7]) for u in d.hir["use"] if u[:2] == where and u[4] == b.owner}
            if (not value or not var["arg"] or not var["copy_type"]
                    or var["ty"] != "std::option::Option<bool>" or e[take]["place"] != root(item_arg)
                    or not e[take]["copy_type"] or e[take]["move_out"] or not a < where[0] < where[1] < z
                    or d.source[slice(*where)].decode() != value or uses != {(item_arg,value)}
                    or operand is not None and operand != (item_arg,value)):
                return
            operand = item_arg,value
            evidence.extend([take,n])
        if len(ordered) == 2:
            left,right = ordered
            op = e[evidence[1]]
            split = op["successor"][0]
            go = only(t for v,t in b.blocks[split]["switch"] if v == "0")
            if go is None:
                return
            gate = b.blocks[go]
            condition = direct_outcome(b,go,right)
            if (not condition or condition[:2] != ("bool",True) or len(gate["targets"]) != 2
                    or len({tuple(at(k)["span"]) for k in ordered}) != 2
                    or not any(x[:2] == ("variant","Continue") and x[2:4] == (split,go)
                               for x in outcomes(b,right))):
                return
            seq = [i for i in b.kind["Assignment"] if e[i]["at"][0] == go]
            if len(seq)!=2:
                return
            first,second = sorted(seq,key=lambda i:e[i]["at"])
            source = dict(local=op["place"]["local"],projection=[dict(downcast=0),dict(field=0)])
            for index,place in ((first,source),(second,e[first]["place"])):
                t = only(b.peers(e[index]["at"],"Copy"))
                if (t is None or e[t]["place"] != place or not e[t]["copy_type"]
                        or e[t]["type"] != "bool" or e[index]["op"] != "Use"):
                    return
            if e[second]["place"] != gate["tested"] or gate["tested"]["projection"]:
                return
        if arrow:
            if prior:
                prefixes = [f"When {name} on L{end} returns early, "]
            elif len(ordered) == 2:
                prefixes = [f"When the {x} ? inside {name} fails, " for x in ("first","second")]
            else:
                prefixes = [f"When the ? inside {name} fails, "]
            return returned,tuple(" ".join(lead+tail for lead in prefixes) for tail in
                ("the call to FromResidual::from_residual supplies this function’s return value.",
                 "FromResidual::from_residual’s result is returned."))
        if operand != (key.local,key.name):
            return
        arg = key.name
        if len(ordered)==2 and m.id.endswith(":dot:duplicate+exit_path_scope_end"):
            return evidence,(
                f"When Rust matches Some, the first ? inside {name} receives a copy of {arg}. "
                f"If it succeeds with true, the second ? inside {name} receives a copy of {arg}.",
                f"On Some, pass a copy of {arg} to the first ? inside {name}. "
                f"If it gives true, pass a copy of {arg} to the second ? inside {name}.")
        if len(ordered)==1 and m.id.endswith(":dot:branch"):
            return evidence[-1:],(
                f"If {name} reaches the ? operator, that operator receives a copy of {arg}.",
                f"If {name} reaches the ? operator, pass a copy of {arg} to it.")
        return
    if key.local == s:
        if m.line == leg[3]:
            if len(complete) == 3:
                extra = ""
                if prior:
                    label = only(x for x,y in d.physical.items() if y == row)
                    if not label:
                        return
                    extra = f" on L{label}"
                text = f"When {name}{extra} finishes without returning early, {subject}" + ENDING
            else:
                text = f"If {subject} is bound and the condition finishes without returning early, {subject} goes out of scope."
            return sorted(normal), tuple(text + " " + suffix for suffix in effect)
        elif m.line == row and len(early) == 2 and not prior:
            expect = tuple(f"When Rust matches Some, {subject} {verb} a String moved from the String in {parameter}. "
                           f"When {name} returns early, {subject} goes out of scope. {suffix}"
                           for verb,suffix in zip(("now holds","gets"),effect,strict=True))
            return sorted(ends), expect
        return
    if prior or len(early) != 2 or len(ends) != 1:
        return
    # The parameter's two empty Drops must be the only ways into
    # the final Return. Any new write or destructor invalidates this.
    sites = [i for i in b.users[owner] if e[i]["k"]=="DropSite"]
    if len(sites) != 2 or set(b.users[owner]) != {move,*sites} or not forced(b,0,switch):
        return
    # At the join a may-initialized bit can come from the None leg.
    # Check the enum decisions and each incoming path separately.
    some = decision(b,switch,sel["switch"][0][1])
    none = decision(b,switch,sel["otherwise"])
    if (not some or some[0][:2] != ("variant","Some") or some[0][4] != disc
            or not none or none[0][:2] != ("variant","None") or none[0][4] != disc):
        return
    first = only(i for i in sites if forced(b,sel["otherwise"],e[i]["at"][0]))
    if first is None:
        return
    other = only(i for i in sites if i != first)
    if (other is None or payload in e[other]["initialized"]
            or not all(forced(b,e[n]["normal"][0],e[first]["at"][0]) for n in normal)
            or not all(forced(b,e[n]["normal"][0],e[other]["at"][0]) for n in ends)):
        return
    # In ElaborateDrops both argument drops became unconditional
    # gotos to the same terminal block, with no glue or flag test.
    graph = {x["bb"]:x for x in b.raw["runtime_graph"] if not x["cleanup"]}
    jumps = [only(x for x in graph.values() if x["at"] == e[i]["at"]) for i in sites]
    if (any(not x or x["op"] != "goto" or x["flag"] or len(x["targets"]) != 1 for x in jumps)
            or jumps[0]["targets"] != jumps[1]["targets"]):
        return
    final = graph.get(jumps[0]["targets"][0])
    if not final or final["targets"] or final["op"] != "other":
        return
    if (any(e[i]["place"] != root(owner) or e[i]["replace"]
            or payload not in e[i]["absent"]
            or b.site(i)["line"] != m.line or b.source(i) != "}" for i in sites)
            or any(not r["cleanup"] and r["place"]["local"] == owner for r in b.raw["runtime"])):
        return
    end = tuple(e[sites[0]]["normal"])
    if (e[sites[0]]["normal"] != e[sites[1]]["normal"] or b.pred[end] != {tuple(e[i]["at"]) for i in sites}
            or tuple(b.blocks[end[0]]["end"]) != end or b.blocks[end[0]]["targets"]):
        return
    return sites, (f"Parameter {parameter} goes out of scope when the function returns. "
                   "Any String it held was moved out, so nothing is dropped.",
                   f"{parameter} goes out of scope on return. No String left to drop.")


def expanded_ends(b,m):
    effect = expanded_effect(b,m)
    if effect and effect[1] == tuple(m.words):
        return effect[0]


def check_macro_boundaries(d):
    """Catch the old doubled endings and require a common early
    reading to account for both writes, even at a shared destructor.
    """
    if b"!(" not in d.source:
        return
    hidden = {q[4] for q in d.hir["question"] if b"!(" in d.source[slice(*q[:2])]
              and d.source[q[1]-1:q[1]] == b")"}
    if not hidden:
        return
    bodies = {}
    for m in d.marks:
        if not m.hit or m.role not in ("fn","dot"):
            continue
        owner = m.binding.body if m.binding else only(k for k in hidden if any(
            q[4] == k and q[2] == m.line for q in d.hir["question"]))
        if owner not in hidden or owner not in d.bodies:
            continue
        repeated = any(w.count("goes out of scope") + w.count("leaves scope") > 1 for w in m.words)
        selected = any(("!(" in w and "returns early, " in w and "out of scope" in w)
                       or "on return. No String left to drop." in w for w in m.words)
        operation = any("FromResidual::from_residual" in w or "the ? operator receives" in w
                        or "inside " in w and "!(" in w or "reaches the ? operator" in w
                        or "moved from the String in" in w and "out of scope" in w for w in m.words)
        if not operation and not repeated and not selected:
            continue
        if owner not in bodies:
            bodies[owner] = Body(d,d.bodies[owner],[])
        effect = expanded_effect(bodies[owner],m)
        if effect:
            for j,word in enumerate(m.words):
                if word != effect[1][j]:
                    d.flag(m,"macro scope end",effect[1][j],j)
                else:
                    d.stats["verified macro boundary"] += 1
        elif operation and any("!(" in w and ("inside " in w or "reaches the ? operator" in w
                     or " on L" in w) for w in m.words):
            # Existing single-operator readings already require a
            # unique HIR operand and a checked copy on the same dot.
            from rv3_words import clauses
            if not any(invocation_clause(c,m,d) == "copy" for w in m.words
                       for c in clauses(w) if "!(" in c):
                d.flag(m,"macro scope end","unproved invocation",0)
            else:
                d.stats["verified macro boundary"] += len(m.words)
        elif selected and any(q[4] == owner and sum(r[:2] == q[:2] for r in d.hir["return"]) == 2
                              for q in d.hir["question"]):
            d.flag(m,"macro scope end","unproved shared return",0)


def condition_clause(s, m, d):
    """Give the new clauses a reading only on their proved drop target."""
    from rv3_words import clauses
    if (not m.binding or m.binding.body not in d.bodies or m.role != "dot"
            or not any(s in clauses(w) for w in m.words)):
        return
    b = Body(d,d.bodies[m.binding.body],[])
    if (let_outcomes(b,m) or condition_component(b,m) or condition_failure(b,m)
            or body_failure(b,m) or separate_failures(b,m)):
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
    # Detect a missing qualifier even if both sentences have
    # individually familiar grammar. Limit this to verified shapes.
    bodies = {}
    for m in d.marks:
        if (not m.hit or m.role != "dot" or not m.binding or m.binding.body not in d.bodies
                or m in chosen or not any(" scope" in w for w in m.words)):
            continue
        if any(re.search(r" is bound and (?:the condition is false|the function reaches) "
                         r"| is bound and the condition is false, |When the (?:first|second|third) \w+\? fails, "
                         r"|When the condition is true, |Rust checks which fields ",w) for w in m.words):
            chosen.append(m)
        elif not m.lane and any(w.count("goes out of scope.") >= 2 for w in m.words):
            if m.binding.body not in bodies:
                bodies[m.binding.body] = Body(d,d.bodies[m.binding.body],[])
            expected = condition_reading(bodies[m.binding.body],m)
            if expected and expected.kind:
                chosen.append(m)
    for m in chosen:
        if m.binding and m.binding.body in d.bodies:
            if m.binding.body not in bodies:
                bodies[m.binding.body] = Body(d,d.bodies[m.binding.body],[])
            b = bodies[m.binding.body]
            if (let_outcomes(b,m) or condition_component(b,m) or condition_failure(b,m)
                    or ordered_input(b,m) or expanded_ends(b,m) or body_failure(b,m)
                    or separate_failures(b,m)):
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
    check_macro_boundaries(d)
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
            if after_question(b, t) or ("!(" in t.m.words[0] and expanded_ends(b, t.m)):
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
