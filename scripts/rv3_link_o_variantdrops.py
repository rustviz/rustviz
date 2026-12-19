"""The two whole drops of a received Option or Result.

Both cuts must follow the same discriminant of the actual call result.
An early exit can be on a different row from the Drop terminator. Tie
it to the failure block, continue arm or short-circuit condition itself.
"""
from rv3_boundaries import edges
from rv3_jump_ends import backedge
from rv3_link_branch_ends import decision
from rv3_link_index_receivers import same_loan
from rv3_link_o_tempends import checked, closing, maker, match_legs, receipt, whole
from rv3_link_patterns import path_to
from rv3_observe import only
from rv3_paths import outcomes, written_row
from rv3_transfers import payload


def fork(b, c):
    w = c.result
    value = b.events[w]
    l = value["place"]["local"]
    ty = b.v[l]["ty"]
    if ty.startswith("std::option::Option<"):
        expected = ("None", "Some")
    elif ty.startswith("std::result::Result<"):
        expected = ("Ok", "Err")
    else:
        return
    bb = value["successor"][0]
    branch = b.blocks[bb]
    real = edges(b, branch["end"])
    if not checked(b, bb) or len(set(real)) != 2 or len(real) != 2:
        return
    cases = {}
    steps = None
    for to, start in real:
        read = decision(b, bb, to)
        if start or not read or read[0][0] != "variant" or steps and read[1] != steps:
            return
        case, steps = read
        cases[case[1]] = case
    if set(cases) != set(expected):
        return
    switch, disc = steps
    tag = b.events[disc]
    if (tag["input"] != value["place"] or tag["place"]["projection"] or not b.scratch(tag["place"]["local"])
            or tag["type"] != "isize" or tag["at"][0] != bb or b.site(disc) != c.site
            or not path_to(b, w, disc) or not b.reaches(w, disc)
            or [(v["name"], v["index"], v["tag"], v["arity"]) for v in tag["variants"]]
            != [(name, j, str(j), int(name != "None")) for j, name in enumerate(expected)]):
        return
    # In particular a move of the payload must not leave us claiming
    # a destruction of the original whole value.
    drops, members = [], []
    for j in b.users[l]:
        e = b.events[j]
        if e["k"] == "DropSite":
            drops.append(j)
        elif e["k"] == "Copy" and e["copy_type"] or e["k"] == "Borrow" and e["kind"] == "Shared":
            item = payload(b, j)
            if (not item or item[0] != cases.get(item[2]["name"]) or item[1] or item[3]
                    or not b.reaches(w, j) or e["k"] == "Borrow" and not same_loan(b, e)):
                return
            members.append(j)
        else:
            return
    if len(drops) != 2 or b.site(drops[0]) != b.site(drops[1]):
        return
    exits = {}
    for i in drops:
        pair = whole(b, i)
        seen = outcomes(b, b.events[i]["at"][0])
        chosen = only(v for v in seen if v[2] == bb)
        if (not pair or pair[0] != w or not chosen or chosen != cases.get(chosen[1])
                or not path_to(b, disc, i, chosen) or seen != outcomes(b, value["at"][0]) + [chosen]):
            return
        exits[chosen[1]] = i, pair[1]
    if set(exits) == set(expected):
        return steps, members, exits


def let_else(b, c, switch, members, exits):
    """A reference into Some extends the value to the block close."""
    h = b.d.hir
    f = only(u for u in h["failure"] if u[4] == b.owner and u[10:12] == tuple(b.site(switch)["span"]))
    if (not f or f[6:] not in h["let"] or f[:4] not in h["block"]
            or not only(u for u in h["initializer"] if u[:4] == c.written[:4] and u[4:] == f[4:])
            or not f[11] < c.written[0] < c.written[1] < f[0] or not b.source(switch).startswith("Some(")):
        return
    j = only(members)
    if j is None:
        return
    e = b.events[j]
    a, z = b.site(j)["span"]
    dest = b.v[e["store"]["local"]] if e["k"] == "Borrow" else None
    if (not dest or not dest["user"] or not dest["immutable_ref"] or not dest.get("pattern")
            or not f[10] <= a < z <= f[11] or payload(b, j)[0][1] != "Some"
            or dest["pattern"]["span"] != list(f[10:12]) or dest["source"] != b.site(j)
            or not path_to(b, j, exits["Some"][0])):
        return
    i = exits["Some"][0]
    end = b.site(i)["span"]
    block = only(u for u in h["block"] if u[0] < f[6] < f[7] <= end[0] and u[1] == end[1])
    if (block and b.source(i) == "}" and written_row(b, i) == block[3] and f[2] == f[8]):
        return {"None": (f[2], f"{f[5]}.0", "entry of the let-else failure block"),
                "Some": (block[3], "", "close of the block holding the reference")}


def matching(b, c, switch, members, exits):
    """An Err arm continues this loop. Only the Ok arm falls through."""
    h = b.d.hir
    a, z = b.site(switch)["span"]
    expr = only(u for u in h["match"] if u[0] == a and u[1] > z == c.written[1])
    if (not expr or b.d.source[a:c.written[0]].strip() != b"match" or not only(
            u for u in h["initializer"] if u[4] == b.owner and u[:4] == expr)):
        return
    arms = {}
    for key, leg in match_legs(b, expr):
        pattern = b.d.source[slice(*leg[8:10])]
        if leg[:4] not in h["arm"] or not pattern.startswith((b"Ok(", b"Err(")):
            return
        tag = pattern.split(b"(", 1)[0].decode()
        if tag in arms:
            return
        arms[tag] = key, leg
    j = only(members)
    if set(arms) != {"Ok", "Err"} or j is None or b.events[j]["k"] != "Copy" or payload(b, j)[0][1] != "Ok":
        return
    ok = arms["Ok"][1]
    key, err = arms["Err"]
    start, stop = b.site(j)["span"]
    jump = only(v for v in h["jump"] if v[4] == b.owner and v[:4] == err[:4] and v[-1] == "continue")
    if (not jump or err[2] != err[3] or not ok[8] < start < stop < ok[9]
            or not path_to(b, j, exits["Ok"][0])):
        return
    loop = only(u for u in h["cycle"] if u[4] == b.owner and u[5] == jump[6]
                and u[0] < expr[0] < expr[1] < u[1])
    err_site = b.events[exits["Err"][0]]["at"]
    close = exits["Ok"][0]
    if (loop and backedge(b, err_site, b.events[switch]["at"][0], loop[:2])
            and written_row(b, close) == expr[3] and b.site(close)["span"][0] == expr[1]
            and b.source(close) == ";"):
        return {"Err": (jump[2], key, "continue in this match arm"),
                "Ok": (expr[3], "", "normal match close")}


def conditional(b, c, switch, members, exits):
    """The call is the second operand of a short-circuiting while."""
    previous = only(outcomes(b, b.events[c.result]["at"][0]))
    if (members or not previous or previous[:2] != ("bool", True)
            or not checked(b, previous[2]) or previous[3] != b.events[c.result]["at"][0]):
        return
    step = decision(b, *previous[2:4])
    if not step or step[0] != previous:
        return
    read, test = step[1]
    gate = b.events[test]
    h = b.d.hir
    pattern = only(u for u in h["test"] if u[4] == b.owner and u[10:14] == c.written[:4]
                   and u[6:8] == tuple(b.site(switch)["span"]))
    if (not pattern or b.source(switch) != "Some(_)" or gate["op"] != "Operator" or gate["operator"] != "Lt"
            or b.site(test)["macros"] or not path_to(b, test, read)):
        return
    binary = only(u for u in h["operation"] if u[4] == b.owner and u[-1] == "binary"
                  and u[6:8] == tuple(b.site(test)["span"]) and u[10:14] == pattern[:4])
    if (not binary or b.d.source[binary[7]:binary[10]].strip() != b"&&" or not only(
            u for u in h["operation"] if u[4] == b.owner and u[-1] == "binary" and u[:4] == binary[6:10]
            and b.d.source[u[7]:u[10]].strip() == b"<")):
        return
    body = only(u for u in h["leg"] if u[4] == b.owner and u[-1] == "if" and u[11:15] == binary[:4]
                and u[:4] in h["block"] and u[7:11] in h["loop"])
    close = exits["Some"][0]
    if (body and b.site(close)["span"][1] == body[1] and b.source(close) == "}"
            and written_row(b, close) == body[3] and body[2] == pattern[2]):
        return ("When " + b.source(test), [test, read],
                {"None": (pattern[2], "", "failed let operand of the while condition"),
                 "Some": (body[3], "", "end of the successful loop body")})


def pair(b, c, plan):
    steps, members, exits = plan
    first = receipt(b, c)
    if not first or b.by_target[first[1][0]].m.lane:
        return
    h, hit, head = first
    via = [c.result, *steps]
    prefix = "When Rust matches "
    if head:
        if "Some" not in exits or not (cond := conditional(b, c, steps[0], members, exits)):
            return
        condition, earlier, positions = cond
        if head != condition + ", ":
            return
        prefix = condition + " and matching "
        via.extend(earlier)
    elif outcomes(b, b.events[c.result]["at"][0]):
        return
    elif "Some" in exits:
        positions = let_else(b, c, steps[0], members, exits)
    else:
        positions = matching(b, c, steps[0], members, exits)
    if not positions:
        return
    for tag, (i, n) in exits.items():
        line, lane, reason = positions[tag]
        if b.rows[i]["rule"] or b.reasons[i]:
            continue
        last = closing(b, i, h, line, lane, {prefix + tag + ", "})
        if not last:
            continue
        b.record([i, n], [hit, last], "returned temporary destroyed on the selected variant",
                 via=via, rows={line: reason}, temporary_drop=c.result)


def run(b):
    for w in b.kind["CallResult"]:
        l = b.events[w]["place"]["local"]
        if not b.scratch(l) or not b.v[l]["needs_drop"] or not (c := maker(b, w)):
            continue
        if plan := fork(b, c):
            pair(b, c, plan)
