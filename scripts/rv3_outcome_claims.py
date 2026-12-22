"""Check opposing outcomes at a brace from rustc events and edited source.

The physical SVG stroke or dot selects an interval. Proof kinds, labels,
producer path witnesses and the plugin's scoring data are not inputs.
"""
from collections import defaultdict
from functools import lru_cache
from html import unescape
import re


def site(body, at):
    return body["sites"]["bb%d[%d]" % tuple(at)]


def at_drops(body, events, bind, condition):
    """Propagate whether the *current* binding has moved, keeping each
    incoming edge to the drop. Stop at storage ends and loop re-entry.
    """
    updates = defaultdict(set)
    for e in events:
        updates[tuple(e["at"])].add(e["k"])
    begin = tuple(bind)
    answer = defaultdict(set)
    seen = set()
    work = [(None, begin, False, False)]
    while work:
        source, at, moved, tested = item = work.pop()
        if item in seen:
            continue
        seen.add(item)
        actions = updates.get(at, ())
        if "DropSite" in actions:
            answer[at].add((source, moved, tested))
            continue
        if "ScopeEnd" in actions or ("Assignment" in actions and source is not None):
            continue
        moved |= "Move" in actions
        block, step = at
        bb = body["blocks"][block]
        if list(at) == bb["end"]:
            a, b = site(body, at)["callsite"]
            tested |= bool(bb.get("switch") and condition[0] <= a < b <= condition[1])
            for dest in bb["targets"]:
                if not body["blocks"][dest[0]]["cleanup"]:
                    work.append((block, tuple(dest), moved, tested))
        else:
            work.append((source, (block, step + 1), moved, tested))
    return answer


def chains(hir, bodies):
    # Locate bindings and the final use by resolved HIR definition,
    # including the desugared loop test. Require two *different* MIR
    # drop sites at the body brace. Only one can have a live resource.
    for leg in hir["leg"]:
        if leg[-1] != "if" or not hir["test"]:
            continue
        start, stop, _, brace, bid = map(int, leg[:5])
        left, right = map(int, leg[11:13])
        tests = [(int(t[6]), int(t[7])) for t in hir["test"]
                 if int(t[4]) == bid and left <= t[0] < t[1] < right]
        if not tests or bid not in bodies:
            continue
        body = bodies[bid]
        for local, decl in enumerate(body["vars"]):
            if not decl.get("user"):
                continue
            for root in decl.get("names", []):
                a, b = root["source"]["callsite"]
                if (root["place"]["projection"] or root["source"]["macros"]
                        or not any(x <= a < b <= z for x, z in tests)):
                    continue
                uses = {(lo, hi, row) for lo, hi, row, _, owner, x, z, *rest in hir["use"]
                        if (int(owner), int(x), int(z)) == (bid, a, b) and start <= lo < hi <= stop}
                events = [e for e in body["events"]
                          if e.get("place", {}).get("local") == local
                          and not body["blocks"][e["at"][0]]["cleanup"]]
                if any(e["place"]["projection"] and e["k"] in ("Move", "Assignment", "DropSite")
                       for e in events):
                    continue
                stores = [e["at"] for e in events if e["k"] in ("Assignment", "CallResult")]
                reads = [e["at"] for e in events if e["k"] == "Move" and e.get("move_out")
                         and not e.get("copy_type")]
                if len(stores) != 1 or len(reads) != 1 or site(body, stores[0])["callsite"] != [a, b]:
                    continue
                use = site(body, reads[0])
                if (*use["callsite"], use["line"]) not in uses:
                    continue
                drops = [e for e in events if e["k"] == "DropSite" and not e["replace"]
                         and site(body, e["at"])["callsite"] == [stop - 1, stop]]
                arrivals = at_drops(body, events, stores[0], (left, right))
                live, empty = [], []
                for drop in drops:
                    at = tuple(drop["at"])
                    paths = arrivals.get(at)
                    if not paths:
                        continue
                    states = {(moved, tested) for _, moved, tested in paths}
                    if states == {(False, True)} and drop["drop_live"]:
                        live.append((at, sorted(paths)))
                    if states == {(True, True)} and not drop["drop_live"]:
                        empty.append((at, sorted(paths)))
                if len(live) == 1 and empty:
                    yield bid, local, root["name"], brace, use["line"], (stores, reads, live, empty)


def closing_words(name, line, brief):
    lead = f"If the condition fails after binding {name}, {name} goes out of scope. "
    effect = "Resource dropped." if brief else "Its resource is dropped."
    past = "leaves scope." if brief else "goes out of scope."
    return lead + effect + f" After the move on L{line}, {name} {past}"


def passes(body, start, use, excluded):
    """Can this successor reach the use without another assignment
    or a storage exit? Ignore cleanup and imaginary edges."""
    work = [start]
    seen = set()
    while work:
        i = work.pop()
        if i in seen:
            continue
        seen.add(i)
        bb = body["blocks"][i]
        if bb["cleanup"]:
            continue
        for step in range(bb["end"][1] + 1):
            if (i, step) in excluded:
                break
            if [i, step] == use:
                return True
        else:
            work.extend(to[0] for to in bb["targets"])
    return False


def separate_ends(raw, hir, body, stores, move, live, ends, subject, brief):
    """Some figures have distinct dots with complementary conditions.
    Reconstruct both prefixes from the variant, checked switch, source
    operand and real false edge. Neither path can borrow the other's text.
    """
    if len(ends) != 2:
        return False
    bind = stores[0]
    at, paths = live[0]
    if len(paths) != 1 or paths[0][0] is None:
        return False
    bb = body["blocks"][paths[0][0]]
    if (not bb.get("switch") or "tested" not in bb
            or body["vars"][bb["tested"]["local"]]["ty"] != "bool"):
        return False
    false = dict(bb["switch"]).get("0", bb["otherwise"])
    true = dict(bb["switch"]).get("1", bb["otherwise"])
    if false != at[0] or not passes(body, true, move, {at, tuple(bind)}):
        return False
    # A downcast with the same field index in a different variant
    # does not supply this binding.
    source = [e["place"] for e in body["events"] if e["k"] == "Move" and e["at"] == bind]
    if len(source) != 1:
        return False
    variants = {v["name"] for e in body["events"] if e.get("op") == "Discriminant"
                for v in (e.get("variants") or []) if source[0] in v["parts"]}
    if len(variants) != 1:
        return False
    a, b = site(body, bb["end"])["callsite"]
    if not any((int(op[10]), int(op[11])) == (a, b) and op[-1] == "binary"
               and int(op[4]) == body["body"] for op in hir["operation"]):
        return False
    operand = raw[a:b].decode()
    simple = any(x == a and z == b and int(owner) == body["body"]
                 for x, z, _, _, owner, *_ in hir["use"])
    yes = operand + (" is true" if simple else "")
    no = (operand if simple else f"({operand})") + " is false"
    prefix = "When matching " + variants.pop() + " and "
    past = "leaves scope." if brief else "goes out of scope."
    effect = "Resource dropped." if brief else "Its resource is dropped."
    choices = [(prefix + yes, prefix + no)]
    if not simple:
        choices.append((f"When ({operand}) evaluates to true", f"When ({operand}) evaluates to false"))
    # A time cue on the successful exit can name an intervening loop
    # with a visible break, but never a loop on the failed guard.
    use = site(body, move)["callsite"][0]
    if any(b < lo < x < z < hi < use and (lo, hi) == (int(p), int(q))
           for lo, hi, *_ in hir["loop"] for x, z, _, _, p, q, *_ in hir["exits"]):
        choices.append(("After the loop", prefix + no))
    return any(sorted(ends) == sorted([f"{when}, {subject} {past}",
               f"{other}, {subject} goes out of scope. {effect}"]) for when, other in choices)


def chain_stop(body, first, goal, forbidden):
    """Every real path must reach goal in this lifetime.

    Check statements as well as terminators. No crossing a new binding,
    a different end, a cycle or a return to reach the required point.
    """
    blocks = body["blocks"]
    done, active = set(), set()
    work = [(tuple(first), False)]
    while work:
        at, leaving = work.pop()
        if leaving:
            active.remove(at)
            done.add(at)
            continue
        if at in done or at == goal:
            continue
        if at in active or at in forbidden:
            return False
        i, n = at
        b = blocks[i]
        if b["cleanup"] or not b["real"] or n > b["end"][1]:
            return False
        if n < b["end"][1]:
            targets = [(i, n + 1)]
        else:
            targets = [tuple(p) for p in b["targets"] if not blocks[p[0]]["cleanup"]]
        if not targets:
            return False
        active.add(at)
        work.append((at, True))
        work.extend((p, False) for p in targets)
    return True


def chain_switch(body, span):
    """Resolve a specific source operand to a tested bool and both legs."""
    switches = [b for b in body["blocks"] if b["real"] and not b["cleanup"]
                and b.get("switch") and site(body, b["end"])["callsite"] == list(span)]
    if len(switches) != 1:
        return
    b = switches[0]
    place = b.get("tested")
    if (not place or place["projection"] or body["vars"][place["local"]]["ty"] != "bool"
            or b.get("invalid") or len(b["switch"]) != 1 or b["switch"][0][0] not in ("0", "1")):
        return
    source = site(body, b["end"])
    if source["macros"] or source["span"] != source["callsite"]:
        return
    yes, no = (dict(b["switch"]).get(x, b["otherwise"]) for x in ("1", "0"))
    if yes == no or sorted(b["targets"]) != sorted([[yes, 0], [no, 0]]):
        return
    writes = [e for e in body["events"] if e.get("place") == place
              and e["k"] in ("Assignment", "CallResult") and not body["blocks"][e["at"][0]]["cleanup"]]
    if len(writes) != 1:
        return
    assign = writes[0]
    i, n = b["end"]
    if (assign["at"] != [i, n-1] or assign["k"] != "Assignment"
            or site(body, assign["at"])["callsite"] != list(span)):
        return
    return tuple(b["end"]), (yes, 0), (no, 0), assign


def chain_operand(raw, hir, body, span, condition, comparison):
    """Match HIR and the actual source of the Boolean or comparison."""
    if not condition:
        return
    test, yes, no, assign = condition
    owner = body["body"]
    a, z = span
    if comparison:
        operations = [op for op in hir["operation"] if int(op[4]) == owner
                      and (op[0], op[1]) == span and op[-1] == "binary"]
        if len(operations) != 1 or assign["op"] != "Operator":
            return
        op = operations[0]
        split = raw[int(op[7]):int(op[10])].strip()
        if split != {"Gt": b">", "Ge": b">=", "Eq": b"==", "Ne": b"!=",
                     "Lt": b"<", "Le": b"<="}.get(assign["operator"]):
            return
    else:
        copies = [e for e in body["events"] if e["at"] == assign["at"] and e["k"] == "Copy"]
        if len(copies) != 1 or assign["op"] != "Use" or copies[0]["place"]["projection"]:
            return
        value = body["vars"][copies[0]["place"]["local"]]
        definitions = {(lo, hi) for x, y, _, _, b, lo, hi, *_ in hir["use"]
                       if (x, y) == span and int(b) == owner}
        if value["ty"] != "bool" or len(definitions) != 1 or not any(
                tuple(name["source"]["callsite"]) in definitions and name["name"] == raw[a:z].decode()
                for name in value["names"]):
            return
    return raw[a:z].decode()


def named_chain(raw, hir, body, local, proof, subject, lines):
    """The full pair of readings on one brace, or no proof.

    The two late tests can reject a binding. Both rejections must
    lead to the live drop. The consuming move can leave either one
    empty endpoint or two distinguished by a later comparison.
    """
    # The XML and browser readers preserve different sets of numeric
    # HIR fields. Normalize only these records, never source text.
    hir = {k: [tuple(int(x) if str(x).isdecimal() else x for x in r) for r in hir[k]]
           for k in ("leg", "operation", "use", "test", "jump", "cycle")}
    stores, reads, live, empty = proof
    if len(stores) != 1 or len(reads) != 1 or len(live) != 1 or len(empty) not in (1, 2):
        return
    bind, move, failed = tuple(stores[0]), tuple(reads[0]), live[0][0]
    bare = {at for at, _ in empty}
    place = {"local": local, "projection": []}
    var = body["vars"][local]
    if not var["needs_drop"] or var["arg"] or var["copy_type"]:
        return
    ops = [e for e in body["events"] if e.get("place") == place
           and not body["blocks"][e["at"][0]]["cleanup"]]
    drops = [e for e in ops if e["k"] == "DropSite"]
    stops = {tuple(e["at"]) for e in ops if e["k"] == "ScopeEnd"}
    if (len(drops) != len(bare) + 1 or len(stops) != len(drops)
            or {tuple(e["at"]) for e in drops} != bare | {failed}
            or any(e["replace"] or not e["normal"] for e in drops)
            or {tuple(e["normal"]) for e in drops} != stops):
        return
    for e in drops:
        alive = tuple(e["at"]) == failed
        if (e["drop_live"] != alive or (place in e["initialized"]) != alive
                or (place in e["absent"]) == alive):
            return
        successors = [p for p in body["blocks"][e["at"][0]]["targets"]
                      if not body["blocks"][p[0]]["cleanup"]]
        if successors != [e["normal"]]:
            return
    actual = [e for e in body["runtime"] if not e["cleanup"] and e.get("place") == place]
    if len(actual) != 1 or tuple(actual[0]["at"]) != failed or actual[0]["guard"] is not None:
        return

    owner = body["body"]
    decl = site(body, bind)["callsite"]
    brace = site(body, failed)["callsite"]
    legs = [leg for leg in hir["leg"] if leg[-1] == "if" and int(leg[4]) == owner
            and leg[1] == brace[1] and leg[11] <= decl[0] < decl[1] <= leg[12]]
    if len(legs) != 1 or raw[slice(*decl)].decode() != subject:
        return
    leg = legs[0]

    def terms(span):
        ops = [op for op in hir["operation"] if int(op[4]) == owner and op[-1] == "binary"
               and tuple(op[:2]) == span and raw[int(op[7]):int(op[10])].strip() == b"&&"]
        if len(ops) == 1:
            return tuple(ops[0][6:8]), tuple(ops[0][10:12])
        return None, None
    left, comparison = terms(tuple(leg[11:13]))
    intro, boolean = terms(left)
    if not intro or not any(tuple(t[:2]) == intro and int(t[4]) == owner and
                            t[6] <= decl[0] < decl[1] <= t[7] for t in hir["test"]):
        return
    first, second = chain_switch(body, boolean), chain_switch(body, comparison)
    name = chain_operand(raw, hir, body, boolean, first, False)
    test = chain_operand(raw, hir, body, comparison, second, True)
    if not name or not test:
        return
    blocked = stops | bare | {bind, move, failed}

    def forces(start, goal):
        return chain_stop(body, start, goal, blocked)
    if not (forces((bind[0], bind[1]+1), first[0]) and forces(first[2], failed)
            and forces(first[1], second[0]) and forces(second[2], failed) and forces(second[1], move)):
        return

    start = move[0], move[1] + 1
    long = f"If the condition fails after binding {subject}, {subject} goes out of scope. Its resource is dropped. "
    short = f"If the condition fails after binding {subject}, {subject} goes out of scope. Resource dropped. "
    if len(bare) == 1:
        if not forces(start, next(iter(bare))):
            return
        success = f"When {name} is true and {test}, {subject} "
        return long + success + "goes out of scope.", short + success + "leaves scope."
    # The other reading names a real break in the current loop.
    # The move must reach the comparison. On false every route must
    # miss the break and end at the *other* empty drop before reentry.
    cycles = [cy for cy in hir["cycle"] if int(cy[4]) == owner
              and tuple(cy[:2]) == tuple(leg[7:9])]
    if len(cycles) != 1:
        return
    cycle = cycles[0][5]
    jumps = [j for j in hir["jump"] if int(j[4]) == owner and j[-1] == "break"
             and j[6] == cycle and leg[0] < j[0] < j[1] < leg[1]]
    if len(jumps) != 1:
        return
    jump = jumps[0]
    branches = [l for l in hir["leg"] if int(l[4]) == owner and l[-1] == "if"
                and leg[0] < l[11] < l[12] < l[0] < jump[0] < jump[1] < l[1] < leg[1]]
    if len(branches) != 1:
        return
    check = tuple(branches[0][11:13])
    gate = chain_switch(body, check)
    written = chain_operand(raw, hir, body, check, gate, True)
    if not written or not forces(start, gate[0]):
        return
    sites = [tuple(e["at"]) for e in body["events"] if e["k"] == "Assignment" and e.get("unit")
             and not body["blocks"][e["at"][0]]["cleanup"]
             and site(body, e["at"])["callsite"] == list(jump[:2])]
    if len(sites) != 1 or not forces(gate[1], sites[0]):
        return
    ends = [p for p in bare if forces(sites[0], p)]
    if len(ends) != 1 or not chain_stop(body, gate[2], next(iter(bare - set(ends))), blocked | set(sites)):
        return

    def panel(row):
        if not lines:
            return row
        found = [i for i, physical in lines.items() if physical == row]
        if len(found) == 1:
            return found[0]
    where = panel(site(body, move)["line"])
    stop = panel(jump[2])
    if not where or not stop:
        return

    def rest(verb):
        return (f"When ({written}) is false, {subject} {verb} after the move on L{where}. "
                f"On the break at L{stop}, in the if {written} branch, {subject} {verb}.")
    return long + rest("goes out of scope"), short + rest("leaves scope")


def inspect_chain_exits(name, svg, hir, bodies, real_line, raw, out, stats):
    cases = list(chains(hir, bodies))
    if not cases:
        return
    for bid, local, subject, brace, move, proof in cases:
        ends, moves = [], []
        for n in svg.iter():
            if n.get("data-rv-kind") != "dot" or n.get("data-rv-var") != subject:
                continue
            line = int(n.get("data-rv-line", 0))
            row = real_line.get(line, line)
            event = n.get("data-rv-event", "").split("+")
            if row == brace and "owner_go_out_of_scope" in event:
                ends.append(n)
            if row == move and "move" in event:
                moves.append((line, n.get("data-hash")))
        stats["condition exit pairs"] += 1
        pair = None
        if len(ends) == 1 and len(moves) == 1:
            pair = named_chain(raw, hir, bodies[bid], local, proof, subject, real_line)
        for attr in ("text", "brief"):
            readings = [unescape(n.get("data-tooltip-" + attr, "")) for n in ends]
            same = (len(moves) == 1 and moves[0][1]
                    and {n.get("data-hash") for n in ends} == {moves[0][1]})
            brief = attr == "brief"
            if same and readings == [closing_words(subject, moves[0][0], brief)]:
                stats["paired scope on one dot"] += 1
            elif same and pair and readings == [pair[brief]]:
                stats["proved named exit"] += 1
            elif same and separate_ends(raw, hir, bodies[bid], proof[0], proof[1][0],
                                        proof[2], readings, subject, brief):
                stats["paired scope on two dots"] += 1
            else:
                stats["unqualified exit"] += 1
                out.append(dict(file=name, body=bid, local=local, issue="unqualified exit",
                                mark=[n.get("data-rv-id") for n in ends], style=attr,
                                reason=[subject, move, brace, proof, readings]))


def edited_read(work, sysroot, compiler, driver, raw):
    """Only an accepted *resolved* insertion refutes a denial. The lint
    keeps an unreachable statement after return out of that evidence."""
    import hashlib
    import json
    import os
    import subprocess

    @lru_cache(None)
    def test(start, stop, name, definition):
        if not re.fullmatch(r"(?:r#)?\w+(?:\.\w+)*", name) or start <= definition:
            return "no such expression"
        prefix = b"\n" if start == stop else b"match (" + raw[start:stop] + b") { _rv3_retained => {\n"
        suffix = b"\n" if start == stop else b"\n_rv3_retained} }"
        first = raw[:start] + prefix + b"let _ = &("
        data = first + name.encode() + b");" + suffix + raw[stop:]
        at = len(first)
        key = hashlib.sha256(b"span-2" + driver + str((at, definition)).encode() + data).hexdigest()
        saved = work/"probes"/("resolved-" + key)
        if saved.exists():
            return saved.read_text()
        command = [work/"hir", "--sysroot", sysroot, *compiler[1:-1], "-Dunreachable-code", "-"]
        result = subprocess.run(command, input=data, capture_output=True)
        if result.returncode == 0:
            uses = [s.split() for s in result.stdout.splitlines() if s.startswith(b"use ")]
            # HIR can include the parentheses around an identifier.
            hits = [u for u in uses if int(u[1]) <= at < int(u[2])
                    and u[-1] == name.split(".")[0].removeprefix("r#").encode()]
            answer = "ok" if len(hits) == 1 and int(hits[0][6]) == definition else "other binding"
        else:
            errors = [json.loads(x) for x in result.stderr.splitlines() if x.startswith(b"{")]
            codes = {(d.get("code") or {}).get("code", "syntax") for d in errors
                     if d["level"] == "error" and any(
                         s["is_primary"] and s["byte_start"] <= at < s["byte_end"]
                         for s in d["spans"])}
            answer = ",".join(sorted(codes)) or "other rejection"
        tmp = saved.with_suffix("." + str(os.getpid()))
        tmp.write_text(answer)
        tmp.replace(saved)
        return answer

    return test


def inspect_returns(name, svg, hir, bodies, real_line, raw, probe, out, stats):
    """Probe a call-valued tail inside its own arm, after evaluation.
    A check after the containing statement answers a different question.
    """
    legs = defaultdict(list)
    for leg in hir["leg"]:
        legs[f"{leg[5]}.{leg[6]}"].append(leg)
    if not legs:
        return
    applications = {(x, z, int(owner)) for x, z, _, _, owner, *_ in hir["application"]}
    seen = set()
    for n in svg.iter():
        if n.get("data-rv-kind") != "branch_line" or not n.get("data-rv-leg"):
            continue
        lane = n.get("data-rv-leg").split("/")[-1]
        if lane not in legs:
            continue
        row = int(n.get("data-rv-line"))
        end = int(n.get("data-rv-line-end", row))
        start, stop = real_line.get(row, row), real_line.get(end, end)
        var = n.get("data-rv-var", "")
        if not re.fullmatch(r"(?:r#)?\w+", var):
            continue
        words = tuple(unescape(n.get("data-tooltip-" + attr, "")) for attr in ("text", "brief"))
        for leg in legs[lane]:
            lo, hi, _, closing, number = map(int, leg[:5])
            if not (start < closing <= stop and number in bodies and raw[hi-1:hi] == b"}"):
                continue
            tails = [(a, b) for a, b, _, h in hir["tail"]
                     if lo < a < b < hi and h == start and not raw[b:hi-1].strip()
                     and (a, b, number) in applications]
            if len(tails) != 1:
                continue
            a, b = tails[0]
            body = bodies[number]
            if not any(bb.get("callee") and site(body, bb["end"])["callsite"] == [a, b]
                       and not bb["cleanup"] for bb in body["blocks"]):
                continue
            declared = {tuple(v["source"]["callsite"]) for decl in body["vars"]
                        for v in decl.get("names", []) if not v["place"]["projection"]
                        and v["name"] == var and not v["source"]["macros"]}
            if len(declared) != 1:
                continue
            (definition, _), = declared
            if (a, b, var, definition, words) in seen:
                continue
            seen.add((a, b, var, definition, words))
            verdict = probe(a, b, var, definition)
            stats["arm tail " + verdict] += 1
            for style, word in enumerate(words):
                denies = any(f in word for f in ("may have moved", "may have been moved",
                              "No read here", "can’t read it here", "can’t use it here"))
                owns = f"{var} still owns " in word or f"{var} owns " in word
                wrong = ((denies and verdict == "ok") or (owns and verdict == "E0382")
                         or (leg[-1] == "else" and word.startswith("In the if ")))
                if wrong:
                    stats["arm tail contradiction"] += 1
                    out.append(dict(file=name, mark=n.get("data-rv-id"), body=number, style=style,
                                    issue="arm tail contradiction",
                                    reason=[lane, a, b, var, definition, verdict, word]))


def inspect_live(d):
    """Recheck the conclusions in the browser, without the proof table.
    A shared or covered target can have different words after binding.
    """
    from dataclasses import replace

    for bid, local, subject, brace, moved, proof in chains(d.hir, d.bodies):
        marks = [m for m in d.marks if m.role == "dot" and m.line == brace and m.binding
                 and (m.binding.body, m.binding.local) == (bid, local)]
        panel_moves = [i for i, row in d.physical.items() if row == moved]
        d.stats["live chain exits"] += 1
        whole = [m for m in marks if m.column == subject]
        pair = None
        if len(whole) == 1 and len(panel_moves) == 1:
            pair = named_chain(d.source, d.hir, d.bodies[bid], local, proof, subject, d.physical)
        for style in range(2):
            shown = [m.words[style] for m in whole if m.hit]
            # A projected column can resolve to the very same declaration.
            # Its companion ending must name the field and parent and agree
            # with the particular path on which the parent actually drops.
            for child in marks:
                if not child.hit or child.column == subject:
                    continue
                binding = child.binding
                fields = {f"{subject}.{field}" for a, z, _, _, v, _, *names in d.hir["binding"]
                          if (a, z, v) == (binding.start, binding.stop, subject)
                          for field in names}
                verb = "leaves scope" if style else "goes out of scope"
                allowed = [s.split(subject + " goes out of scope.")[0]
                           + f"{child.column} {verb} with {subject}." for s in shown
                           if subject + " goes out of scope." in s and "dropped." in s]
                if child.column not in fields or allowed != [child.words[style]]:
                    d.flag(child, "field at condition exit", [sorted(fields), allowed], style)
                else:
                    d.stats["paired field exit"] += 1
            if len(panel_moves) == 1 and shown == [closing_words(subject, panel_moves[0], style)]:
                d.stats["live single exit"] += 1
                continue
            if pair and shown == [pair[style]]:
                d.stats["live named exit"] += 1
                continue
            if separate_ends(d.source, d.hir, d.bodies[bid], proof[0], proof[1][0],
                             proof[2], shown, subject, style):
                d.stats["live separate exit"] += 1
                continue
            detail = [bid, local, subject, brace, moved, proof, shown]
            if marks:
                d.flag(marks[0], "condition exit", detail, style)
            else:
                d.issues.append(dict(file=d.name, issue="no condition exit", why=detail, style=style))
                d.stats["!no condition exit"] += 1

    if not d.hir["leg"]:
        return
    apps = {(x, z, owner) for x, z, _, _, owner, *_ in d.hir["application"]}
    for m in d.marks:
        leg = d.leg(m)
        if (m.role != "branch_line" or not leg or not m.hit or not m.binding
                or m.binding.name != m.column or not m.line < leg[3] <= m.end):
            continue
        lo, hi = leg[:2]
        if d.source[hi-1:hi] != b"}" or not any(
                lo < a < b < hi and h == m.line and not d.source[b:hi-1].strip()
                and (a, b, m.binding.body) in apps for a, b, _, h in d.hir["tail"]):
            continue
        # Drawing.inserts wraps the tail in a match at the closing
        # boundary. A use after the containing let can see another name.
        result = d.probe(replace(m, line=leg[3]), m.binding, m.binding.name)
        d.stats["live arm tail " + result] += 1
        for style, words in enumerate(m.words):
            if ((result == "ok" and re.search(
                    r"may have (?:been )?moved|No read here|can’t read it here|can’t use it here", words))
                    or (result == "E0382" and re.search(r"\b(?:still )?owns ", words))):
                d.flag(m, "live arm return", [result, leg], style)
