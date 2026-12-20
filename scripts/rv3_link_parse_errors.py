"""The moved error in a failed integer parse, through an identity conversion.

Only the read from Break moves the original payload. The private stores,
their operands and the call into _0 establish where that error goes.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, on_site
from rv3_departures import routes
from rv3_link_try import QUESTION, alternatives, operator, read_into
from rv3_observe import READS, only
from rv3_paths import check_path, outcomes
from rv3_transfers import noncopy

RESULT = "std::result::Result<i32, std::num::ParseIntError>"
ERROR = "std::result::Result<std::convert::Infallible, std::num::ParseIntError>"
SECOND = "When one ? succeeds and the next fails, "


def live(block):
    return block["real"] and block["checked"] and not block["cleanup"]


def edge(b, src, dest):
    block = b.blocks[src]
    return (live(block) and live(b.blocks[dest]) and [dest, 0] in block["targets"]
            and [dest, 0] in block["checked_targets"] and dest not in block.get("invalid", ()))


def normal(b, c):
    src, _ = c.block["end"]
    dest, pos = b.events[c.result]["successor"]
    return (not pos and edge(b, src, dest)
            and [p for p in c.block["targets"] if not b.blocks[p[0]]["cleanup"]] == [[dest, 0]])


def whole(b, j):
    """Every forwarding operand after extraction is the entire value."""
    e = b.events[j]
    p = e["place"]
    return (not p["projection"] and not e["fields"] and not e.get("auto_ref") and not e.get("unsize_slice")
            and e["type"] == b.v[p["local"]]["ty"] and not b.v[p["local"]]["copy_type"])


def branch(b, parse, c, n, test, m):
    """Check the real failure edge, and the earlier Continue if present."""
    case = outcomes(b, b.events[n]["at"][0])
    before = outcomes(b, b.events[c.result]["at"][0])
    if len(before) > 1 or len(case) != len(before)+1 or case[:-1] != before:
        return
    kind, name, bb, arm, disc = case[-1]
    block = b.blocks[bb]
    target = b.events[n]["at"][0]
    if (kind != "variant" or name != "Break" or test[1] != disc
            or b.events[c.result]["successor"] != [bb, 0] or not edge(b, bb, arm)
            or dict(block["switch"]).get("1") != arm or not edge(b, arm, target)
            or b.blocks[arm]["targets"] != [[target, 0]]):
        return
    start = parse.block["end"][0]
    if not before and start == 0:
        return "If parsing fails, ", "On failure, "
    if not before:
        return
    kind, name, bb, arm, disc = before[0]
    if (kind != "variant" or name != "Continue" or not edge(b, bb, arm) or arm != start
            or dict(b.blocks[bb]["switch"]).get("0") != arm or not check_path(b, n, m, SECOND)):
        return
    p = b.events[disc]["input"]
    earlier = only(b.defs[p["local"]]) if p and not p["projection"] else None
    op = operator(b, earlier) if earlier is not None else None
    if (op and normal(b, op[0]) and b.events[earlier]["successor"] == [bb, 0]
            and not outcomes(b, op[0].block["end"][0])
            and (arms := alternatives(b, op[0])) and arms[2][1] == disc
            and op[0].site["span"][1] < c.site["span"][0]):
        return SECOND, SECOND


def initializer(b, c, dest, l, t):
    """Tie the function mark to the binding written on success."""
    m = t.m
    handle = m.endpoints[1]
    key = b.binding(m, handle)
    line = c.site["line"]
    a, z = c.site["span"]
    q = only(q for q in b.d.hir["question"] if q[4] == b.owner and q[2] == line)
    decl = only(h for h in b.d.hir["initializer"] if h[4] == b.owner and h[:2] == (a, z))
    return (key and key.local == l and key.body == b.body and key.name == b.root(l)
            and q == (a, z, line, line, b.owner) and decl and b.d.decls.get(key) == decl[6:10]
            and decl[10:12] == (key.start, key.stop) and decl[10:12] in b.d.tokens[handle]
            and b.site(dest)["span"] == [a, z] and only(b.defs[l]) == dest
            and only(u for u in b.overlays[1, l] if u.m.line == line and u.m.role == "fn") is t)


def parse_error(b, parse, c, negative, path, dest, t, launched):
    m = t.m
    i, n = negative
    l = b.events[dest]["place"]["local"]
    line = c.site["line"]
    h = parse.written
    if (b.rows[n]["rule"] or b.reasons[n] or not m.hit or m.lane or m.column or m.binding
            or m.line != line or m.end != line or not on_site(b, n, m) or not on_site(b, dest, m)
            or m.symbols != ("parse", b.root(l)) or column(b, l, m, 1) != b.root(l)
            or not initializer(b, c, dest, l, t)
            or not h or h[-1] != "method" or parse.target() != "parse"
            or parse.block["callee"] != "core::str::<impl str>::parse"
            or not parse.block.get("method") or parse.block.get("call_source") != "Normal"
            or set(parse.args) != {1} or not normal(b, parse) or not normal(b, c)
            or b.events[parse.result]["successor"] != [c.block["end"][0], 0]
            or h[:2] != (c.site["span"][0], c.site["span"][1]-1)
            or b.source(c.result) != b.source(parse.result)+"?"
            or not (recv := parse.argument(0)) or list(recv[:2]) != parse.block["arguments"][0]["span"]
            or parse.site["lowering"] or parse.site["span"] != parse.site["callsite"]):
        return
    receiver = b.events[parse.args[1]]
    if (receiver["k"] != "Move" or not receiver["move_out"] or not receiver["copy_type"]
            or receiver["place"]["projection"] or receiver["fields"] or erased(receiver["type"]) != "&str"
            or b.v[receiver["place"]["local"]]["ty"] != "&str"):
        return
    op = operator(b, c.result)
    arms = alternatives(b, c) if op else None
    if (not arms or op[2] != parse.result or arms[1] != negative or not noncopy(b.events[op[1]])
            or b.events[op[1]]["type"] != RESULT or not b.v[l]["ty"] == b.events[dest]["type"] == "i32"
            or not all(whole(b, j) for j in (parse.result, op[1], c.result, *path))):
        return
    prefixes = branch(b, parse, c, n, arms[2], m)
    if not prefixes or launched[1:] != ([0, 1], [0, 1]):
        return
    texts = [[a+s for a,s in seq] for seq in t.words]
    if texts != [["The result of parse moves to the ? operator.",
                  prefixes[0] + "? moves the error into the Err returned to the caller."],
                 ["Move from parse’s result to the ? operator.",
                  prefixes[1] + "? moves the error into the returned Err."]]:
        return

    _, r, put, sent, ret = path
    end = call(b, ret)
    departure = routes(b.d, b.raw).sources.get(tuple(b.events[ret]["at"]))
    if (not end or not normal(b, end) or end.args != {1: sent} or end.site != c.site
            or not departure or not departure.residual or departure.line != line
            or departure.span != tuple(c.site["span"]) or not on_site(b, ret, m)
            or b.v[0]["ty"] != RESULT or b.events[ret]["type"] != RESULT
            or end.block["arguments"] != [b.site(n)] or QUESTION not in b.site(n)["lowering"]
            or b.site(n)["span"] != b.site(n)["callsite"] or b.site(n)["macros"]
            or not read_into(b, put, r) or sole(b, put) != sent or not b.reaches(i, r)
            or only(j for j in b.users[b.events[i]["place"]["local"]] if b.events[j]["k"] in READS) != r
            or any(b.events[j]["type"] != ERROR or b.site(j) != b.site(n) for j in (i, put, r))
            or any(not noncopy(b.events[j]) or b.events[j]["type"] != ERROR for j in (n, r, sent))
            or any(b.events[j]["at"][0] != end.block["end"][0] for j in (n, r))):
        return
    b.record([n], [launched, (t.target, [1, 1], [1, 1])],
             "parse error moved from Break into the returned Err",
             via=[dest, parse.result, op[1], c.result, *arms[2], *path])
