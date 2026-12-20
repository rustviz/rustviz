"""A lexical end shared by all normal paths out of one HIR binding.

A handle can be reused outside the binding's enclosing block. Require
its actual binding token on the column and check every declaration
there for competing ends. Establish a complete cut after the storage
was initialized, even when a later test can skip the successful body.
"""
from rv3_departures import routes
from rv3_link_exits import endpoint
from rv3_link_o_boxonly import contrary
from rv3_link_payloads import agreement
from rv3_observe import only, quote
from rv3_paths import check_path, direct_outcome, written_row


def enclosure(b, write, n):
    e = b.events[write]
    v = b.v[e["place"]["local"]]
    src = v["source"]
    binding = v.get("pattern")
    if (not binding or binding["macros"] or src["macros"] or b.site(write)["macros"]
            or e["k"] not in {"Assignment", "CallResult"} or e["place"] != b.events[n]["place"]):
        return
    pat = tuple(binding["span"])
    begin, end = src["span"]
    if not pat[0] <= begin < end <= pat[1]:
        return
    a, z = b.site(n)["span"]
    w, y = b.site(write)["span"]
    if not pat[1] <= a < z or y > a:
        return
    block = only(r for r in b.d.hir["block"] if r[1] == z and r[0] < a)
    if not block:
        return
    if test := only(t for t in b.d.hir["test"] if t[4] == b.owner and t[6:8] == pat):
        if not (pat[0] <= w < y <= pat[1] and w <= begin < end <= y):
            return
        arm = only(h for (owner, _), h in b.d.legs.items() if owner == b.owner and h[-1] == "if"
                   and h[:2] == block[:2] and h[8] <= test[0] < test[1] <= h[9] <= h[0])
        if arm:
            return "if let"
        return
    stmt = only(r for r in b.d.hir["let"] if r[4:6] == pat and r[0] <= w < y <= r[1])
    if (stmt and block[0] <= stmt[0] < stmt[1] <= a and not any(
            block[0] < r[0] <= stmt[0] < stmt[1] <= r[1] < z for r in b.d.hir["block"])):
        return "let"


def complete(b, write, ends):
    """Every path hits one of these ends. No end has an outside entry.

    Moving, changing or dropping the value doesn't end the storage.
    The cut concerns StorageDead only.
    """
    start, offset = b.events[write]["at"]
    cut = {b.events[j]["at"][0]: j for j in ends}
    if len(cut) != len(ends):
        return False
    active = set()
    done = set()
    reached = set()

    def visit(k):
        if k in active:
            return False
        if k in done:
            return True
        bb = b.blocks[k]
        if not bb["real"] or bb["cleanup"]:
            return False
        if k in cut:
            n = cut[k]
            pos = b.events[n]["at"][1]
            if pos > bb["end"][1] or (k == start and pos <= offset):
                return False
            reached.add(n)
        else:
            steps = [(to, pos) for to, pos in bb["targets"]
                     if not b.blocks[to]["cleanup"] and to not in bb.get("invalid", ())]
            if not steps or k == start and b.events[write].get("successor") and (
                    steps != [tuple(b.events[write]["successor"])]):
                return False
            if len(steps) > 1 and not all(direct_outcome(b, k, to) for to, _ in steps):
                return False
            active.add(k)
            if not all(pos == 0 and visit(to) for to, pos in steps):
                return False
            active.remove(k)
        done.add(k)
        return True

    if not visit(start) or reached != set(ends):
        return False
    for k in done - {start}:
        before = b.pred.get((k, 0))
        if not before or any(j not in done or j in cut for j, _ in before):
            return False
    return True


def identify(b, l, m, row):
    key = m.binding
    if (not key or (key.body, key.local) != (b.body, l)
            or m.role != "dot" or m.endpoints != (m.handle, None)
            or (m.line, m.end) != (row, row) or m.column != b.d.columns.get(m.handle)
            or key.name != b.root(l) or key.name != m.column
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key
            or (key.start, key.stop) not in b.d.tokens[m.handle]
            or key not in b.d.declared[m.handle] or b.binding(m, m.handle) not in (None, key)
            or not only(h for h in b.d.hir["definition"] if h[4] == b.owner
                        and h[:2] == (key.start, key.stop) and h[-1] == key.name)):
        return
    a, z = b.v[l]["source"]["span"]
    if not a <= key.start < key.stop <= z:
        return
    for other in b.d.declared[m.handle]:
        if other == key:
            continue
        if any(s.get("ends_slot") == other.local and s["line"] == row
               for s in b.d.bodies[other.body]["sites"].values()):
            return
    return key.name


def receipts(b, l, ends):
    row = written_row(b, ends[0])
    for t in b.participants[l]:
        m = t.m
        name = identify(b, l, m, row)
        if not name or not routes(b.d, b.raw).lane(m, b.site(ends[0])["span"]):
            continue
        label = quote(name)
        scope = {name + " goes out of scope.", name + " leaves scope."}
        if any(sum(body in scope for _, body in words) != 1 for words in t.words):
            continue

        conditional = any(contrary(b, n) for n in ends)

        def shared(mark, seq, pos, width):
            prefix = seq[pos][0]
            if conditional and not prefix.startswith(("When ", "In the ")):
                return False
            return (prefix != "On this path, " and all(check_path(b, n, mark, prefix) for n in ends))

        hit = t.match(label + r" goes out of scope\.", label + r" (?:leaves|goes out of) scope\.", context=shared)
        if agreement(t, hit) is not None:
            yield hit


def run(b):
    for l in sorted({b.events[n]["place"]["local"] for n in b.kind["ScopeEnd"] if not b.reasons[n]}):
        ends = [n for n in b.users[l] if b.events[n]["k"] == "ScopeEnd"]
        write = only(b.defs[l])
        if (not ends or write is None or any(b.reasons[n] or not endpoint(b, n) for n in ends)
                or len({tuple(b.site(n)["span"]) for n in ends}) != 1
                or len({written_row(b, n) for n in ends}) != 1
                or any(routes(b.d, b.raw).origins(b.events[n]["at"]) != {None} for n in ends)
                or not (form := enclosure(b, write, ends[0])) or not complete(b, write, ends)):
            continue
        hit = only(receipts(b, l, ends))
        if hit:
            b.record(ends, [hit], form + " storage ends on every normal path to the closing span", via=[write])
