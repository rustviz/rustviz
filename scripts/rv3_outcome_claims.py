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
        for attr in ("text", "brief"):
            readings = [unescape(n.get("data-tooltip-" + attr, "")) for n in ends]
            same = (len(moves) == 1 and moves[0][1]
                    and {n.get("data-hash") for n in ends} == {moves[0][1]})
            brief = attr == "brief"
            if same and readings == [closing_words(subject, moves[0][0], brief)]:
                stats["paired scope on one dot"] += 1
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
