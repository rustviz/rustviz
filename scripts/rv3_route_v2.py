"""V2's drawing conventions for rv3_route_check.py's differences.

The route checker walks one MIR path and expects the line to go from each
event to the next with no other dot between. The drawing is one figure for
all paths, so it differs in a few ways that are right. `explained` names
the one that makes a row right, or None: then the row is a finding. Every
one is read from what is drawn (or, for a loop's back edge, from the CFG);
none is a tolerance.
"""

import math
import re
import xml.etree.ElementTree as ET
from collections import defaultdict
from types import SimpleNamespace as N

from rv3_route_check import hidden, location, path, pt

# The value has left the column, or the reference has had its last use.
GONE = {"move", "static_die", "mutable_die", "hold_end", "loan_end", "last_use", "ref_last_use", "loop_exit_move",
        "ref_go_out_of_scope", "owner_go_out_of_scope", "scope_end", "exit_path_drop", "exit_path_scope_end",
        "exit_path_move", "owner_drop_unless_returned", "temporary_drop"}
SCOPE_END = {"owner_go_out_of_scope", "ref_go_out_of_scope", "scope_end", "exit_path_drop", "exit_path_scope_end"}
BORROW = {"static_borrow", "mutable_borrow"}
EXIT = {"exit_path_drop", "exit_path_scope_end", "exit_path_move"}
# Dots that say how the line runs, not what happens to the value.
SHAPE = {"branch", "branch_join", "guard_fail", "loop_end"}
# How V2's words name the path a sentence is about. ("The borrow ends when
# len returns." says when, not on which path.)
NAMES_PATH = re.compile(
    r"\b(?:[Ww]hen(?! (?:the (?:call in|function) ?)?\S* ?returns(?:[.,;]|$| and))|[Ii]f|[Ii]n the .{1,60}? (?:arm|branch)|[Oo]n (?:this|each|early|return|every|an?|the|some|both)\b"
    r"|[Aa]fter the loop|[Ff]or (?:values|None|Some|Ok|Err)|[Aa]t the join|[Ss]ome (?:incoming )?paths|on both paths"
    r"|[Ww]ith the \w+ pattern\b)")
# A reference whose holder is not read again has no line from there on.
LAST_USE = re.compile(r"\b[Tt]his is the last direct use of the (?:current )?reference in ")
HOLDS_REFERENCE = re.compile(r" now holds an? (?:im)?mutable reference\.")
# A failed guard goes on to the next arm.
GUARD = re.compile(r"\bif\b.*=>")
LEAVES = re.compile(r"\?|\b(?:return|break|continue|panic|unreachable)\b")


def offset(p, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    size = dx * dx + dy * dy
    t = 0 if not size else max(0, min(1, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / size))
    return math.dist(p, (a[0] + t * dx, a[1] + t * dy))


def plain(node):
    return re.sub("<[^>]*>", "", node.get("data-tooltip-text") or "").strip()


def marks(svg):
    """Every dot by id: its circles, column, events, words, and whether a
    painted line of its column comes from above it and goes on below it."""
    lines, nodes, arrows = defaultdict(list), [], []

    def visit(node, h):
        if hidden(node):
            return
        h = node.get("data-hash") or h
        tag = node.tag.rsplit("}", 1)[-1]
        if tag == "line" and h and not hidden(node, True):
            lines[h].append((pt(node.get("x1"), node.get("y1")), pt(node.get("x2"), node.get("y2"))))
        if node.get("data-rv-kind") == "dot":
            inner = h or next((c.get("data-hash") for c in node.iter() if c.get("data-hash")), "")
            nodes.append((node, inner))
        if node.get("data-rv-kind") in ("arrow", "fn"):
            arrows.append(node)
        for child in node:
            visit(child, h)

    visit(ET.fromstring(svg), "")
    # What an arrow says is said for the dot it starts or ends at.
    told = defaultdict(list)
    for node in arrows:
        words = plain(node)
        for end in (node.get("data-rv-var"), node.get("data-rv-to")):
            told[end, node.get("data-rv-line")].append(words)
    out = {}
    for node, h in nodes:
        points = [pt(c.get("cx"), c.get("cy")) for c in node.iter() if c.get("cx")]
        if not points:
            continue
        ends = [seg for seg in lines[h]
                # (A hollow line's two sides are 1.75 px from its middle.)
                if any(offset(c, *seg) < 2.5 or math.dist(c, seg[0]) < 6 or math.dist(c, seg[1]) < 6 for c in points)]
        top, foot = min(c[1] for c in points), max(c[1] for c in points)
        out[node.get("data-rv-id")] = N(
            id=node.get("data-rv-id"), hash=h, points=points, line=int(node.get("data-rv-line") or 0),
            events=set((node.get("data-rv-event") or "").split()),
            words=plain(node), told=told[node.get("data-rv-var"), node.get("data-rv-line")],
            cuts=set(re.findall(r"bb\d+\[\d+\]", node.get("data-rv-effect") or "")),
            leaves=set(re.findall(r"\b(?:Move|Drop|TempDrop|ScopeEnd|HoldEnd|StorageDead)@(bb\d+\[\d+\])",
                                  node.get("data-rv-effect") or "")),
            strokes=ends, alone=not ends, above=any(min(a[1], b[1]) < top - 6 for a, b in ends),
            below=any(max(a[1], b[1]) > foot + 6 for a, b in ends))
    return out


def names_path(dot):
    """Its words, or for a dot without words those of its arrow, say on
    which path it happens."""
    return bool(NAMES_PATH.search(dot.words or " ".join(dot.told)))


def one_stroke(a, b):
    """The two dots are circles of one mark, and a stroke leads from one
    down to the other. (A stroke says nothing of a way back up.)"""
    at = lambda end: {p for p in a.points if math.dist(p, end) < 6}
    return a is b and any(at(p) and at(q) and at(p) != at(q) for p, q in a.strokes)


def gone(row, dot):
    """The value ends at `dot` on every way of the row's. (A guard's dot is
    also the arm's: its move isn't on the way of a failed guard.)"""
    if dot.events & {"last_use", "ref_last_use"} or LAST_USE.search(dot.words):
        return True
    if not dot.events & GONE:
        return False
    ways = [{c for p in way["path"] for c in p.split("~")} for way in row["proof"].get("mir", ())]
    return not dot.leaves or all(dot.leaves & way for way in ways)


def always(machine, row, dot):
    """No way of the row's gets past `dot`: what it tells happens on every path."""
    if not dot.cuts:
        return False
    for route in row["proof"].get("mir", ()):
        first, last = location(route["path"][0]), location(route["path"][-1])
        if path(machine.next, first, last, [p for p in machine.next if any(location(c) == p[:2] for c in dot.cuts)
                                            and p not in (first, last)]):
            return False
    return True


def one_pass(machine, first, last):
    """`first` runs in a loop and `last` after it: the line shows one pass
    and goes on to what follows. (Two arms inside one loop are both in it.)"""
    before = defaultdict(set)
    for p, targets in machine.next.items():
        for q in targets:
            before[q].add(p)
    for tail, head in machine.back:
        loop, todo = {head, tail}, [tail]
        while todo:
            p = todo.pop()
            if p == head:
                continue
            for q in before[p]:
                if q not in loop:
                    loop.add(q)
                    todo.append(q)
        if all(p in loop for p in first) and not any(p in loop for p in last):
            return True
    return False


def next_pass(machine, row):
    """`to` comes after `from` only by way of a loop's back edge."""
    ways = row["proof"].get("mir", ())
    return bool(ways) and all(any((x, y) in machine.back for x, y in zip(w, w[1:]))
                              for w in ([location(p) for p in way["path"]] for way in ways))


def leaves_early(machine, row, before, source):
    """The path of `row` leaves the function's or the loop's normal way
    before the row `before`, at a `?`, a `return`, a `break`: what stands
    below that on the line is not on it, and no reader takes it to be."""
    def exits(route):
        lines = [machine.sites[p]["line"] for p in route["path"] if "~" not in p and "line" in machine.sites.get(p, {})]
        lines = [n for n in lines if n <= before and n <= len(source)]
        # (Values are dropped at the closing braces on the way out.)
        lines = [n for n in lines if source[n - 1].strip(" \t});,")]
        return bool(lines) and bool(LEAVES.search(source[max(lines) - 1].split("//")[0]))
    return all(exits(route) for route in row["proof"].get("mir", ()))


def on_exit_stub(dot):
    return bool(dot.events & EXIT) and dot.above and not dot.below


def ends_line(dot):
    return dot.above and not dot.below


def beside(a, b):
    """On another lane of the same column."""
    return not {p[0] for p in a.points} & {p[0] for p in b.points}


def lane_exits(a, b, dots, source):
    """The lane `a` is on ends above `b` at an exit: at the value's scope
    end, which stands straight below `a` on the row of a `return`, `break`
    or `?` (or of the brace that closes it)."""
    def exits(d):
        lines = [n for n in range(1, d.line + 1) if source[n - 1].strip(" \t});,")]
        return bool(lines) and bool(LEAVES.search(source[lines[-1] - 1].split("//")[0]))
    return any(d.hash == a.hash and ends_line(d) and d.events & (SCOPE_END | {"conditional_release"}) and exits(d)
               and any(p[0] == q[0] and p[1] <= q[1] for p in a.points for q in d.points)
               and max(c[1] for c in d.points) < min(c[1] for c in b.points) for d in dots.values())


def explained(row, dots, machines, source):
    a, b = dots.get(row["from"]), dots.get(row["to"])
    if a is None or b is None:
        return None
    reason, proof = row["reason"], row["proof"]
    machine = machines.get(row["body"])
    if reason == "unconnected-neighbors":
        if a.alone or b.alone:
            return "stands-alone"  # (whether it may: common/lone_dots.rs)
        if one_stroke(a, b):
            return "one-stroke"  # joined; the checker looked at another circle of the mark
        if gone(row, a):
            return "value-gone"
        if lane_exits(a, b, dots, source):
            return "after-an-exit"  # its lane ends at the exit; `b` is for who stayed
        if (not a.below and not b.above and "acquire" in b.events and "owner_drop_at_reassign" not in b.events
                and (b.events & BORROW or HOLDS_REFERENCE.search(a.words))):
            return "new-value"  # a reference overwritten unread
        if machine and b.line < a.line and next_pass(machine, row):
            return "one-drawn-pass"  # the next pass starts at the loop's top
        if a.line == b.line and on_exit_stub(b):
            return "exit-stub"  # it leaves the line just above its row's own mark
        if "staged_init" in a.events and a.above | a.below:
            return "staged-value"  # (whether its dashed line joins at a dot: line-ends-nowhere)
        return None
    if reason == "intervening-event":
        through = proof.get("through") or []
        between = [d for d in dots.values() if d.hash == a.hash and d.events - SHAPE
                   and any(math.dist(c, q) < 1 for c in d.points for q in through[1:-1])]
        if all(names_path(d) for d in between):
            return "arm-named"
        between = [d for d in between if not names_path(d)]
        if machine and all(always(machine, row, d) for d in between):
            return "on-every-path"
        if machine and all(always(machine, row, d) or leaves_early(machine, row, d.line, source) for d in between):
            return "after-an-exit"
        return None
    if row["family"] == "merged":
        return "arm-named" if names_path(a) else None
    if row["family"] == "unsupported":
        if names_path(a) and names_path(b):
            return "arm-named"
        if names_path(a) and a.events & EXIT:
            return "after-an-exit"  # the exit is named; what follows is for who stayed
        omitted = [dots.get(o["mark"]) for o in proof.get("omitted", ())]
        if omitted and on_exit_stub(b) and all(o and o.line == b.line for o in omitted):
            return "exit-stub"  # the stub leaves the line above the row's own mark
        guards = any(GUARD.search(line) for line in source[a.line - 1:b.line])
        if omitted and not guards and all(o and names_path(o) for o in omitted):
            # A scope end stands in a MIR block that several ways out share.
            # Its dot is right if the others' dots are for other paths.
            if names_path(b) and b.events & GONE:
                return "arm-named"
            if ends_line(b) and b.events & GONE and all(o.line > b.line or beside(o, b) for o in omitted):
                return "exit-stub"
        if machine and proof.get("first") and proof.get("second") and one_pass(
                machine, [location(x) for x in proof["first"]], [location(x) for x in proof["second"]]):
            return "one-drawn-pass"
    return None
