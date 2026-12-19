"""Early storage ends and destruction on the Break edge of a written ?.

A try block can feed its own result, and a closure can feed its caller.
The departure need not be an explicit source return. The same HIR
operator must account for the switch, the residual payload, its typed
transfer, the closing path and the dot.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_calls import call
from rv3_contact import column, qualifier
from rv3_link_branch_ends import decision
from rv3_link_exits import endpoint
from rv3_link_o_boxonly import contrary
from rv3_link_o_normal import retained
from rv3_link_payloads import agreement
from rv3_link_try import alternatives, operator, read_into
from rv3_observe import LEND, READS, only, quote
from rv3_paths import check_path, outcomes
from rv3_transfers import using


def transfer(b, c, err, case, n):
    """Trace the residual through both stores to the actual exit call."""
    end = only(j for j in b.kind["CallResult"] if j != c.result and b.site(j) == c.site)
    if end is None or not (leave := call(b, end)) or set(leave.args) != {1}:
        return
    lang = leave.block.get("lang")
    target = b.events[end]["place"]
    if lang == "FromResidual":
        if (target != dict(local=0, projection=[])
                or leave.block["callee"] != "std::ops::FromResidual::from_residual"):
            return
    elif (lang != "ResidualIntoTryType" or target["projection"]
          or leave.block["callee"] != "std::ops::try_trait::residual_into_try_type"
          or not only(h for h in b.d.hir["jump"] if h[4] == b.owner and h[-1] == "break"
                      and h[:2] == tuple(b.site(err[0])["span"]))):
        return
    read = leave.args[1]
    put = b.definition(read)
    if put is None or (source := using(b, put)) is None:
        return
    x, y = err
    e = b.events[read]
    # The lowered residual has a compiler binding. Only its next copy
    # into the call operand is an anonymous scratch slot.
    slot = b.events[x]["place"]
    if (not read_into(b, put, source) or b.events[source]["place"] != slot
            or only(b.defs[slot["local"]]) != x or not b.reaches(x, source)
            or only(i for i in b.users[slot["local"]] if b.events[i]["k"] in READS | LEND) != source
            or sole(b, put) != read
            or b.events[source]["copy_type"] != b.events[y]["copy_type"]
            or e["k"] != "Move" or not e["move_out"] or e["place"]["projection"]
            or erased(e["type"]) != erased(b.events[y]["type"])
            or e["copy_type"] != b.events[y]["copy_type"]
            or leave.block["arguments"] != [b.site(y)]
            or erased(b.events[end]["type"]) != b.v[target["local"]]["ty"]
            or case not in outcomes(b, b.events[end]["at"][0])
            or not b.reaches(end, n)):
        return
    return [source, put, read, end]


def branch(b, n):
    cases = outcomes(b, b.events[n]["at"][0])
    case = only(u for u in cases if u[:2] == ("variant", "Break"))
    if not case or contrary(b, n):
        return
    via = []
    for u in cases:
        proof = decision(b, *u[2:4])
        if not proof or proof[0] != u:
            return
        via.extend(proof[1])
    discr = case[4]
    place = b.events[discr]["input"]
    j = only(b.defs[place["local"]])
    if (j is None or b.events[j]["place"] != place or b.events[j]["k"] != "CallResult"
            or not b.reaches(j, discr) or not (made := operator(b, j))):
        return
    c, arg, maker = made
    arms = alternatives(b, c)
    if (not arms or case[4] != arms[2][1]
            or only(h[:2] for h in b.d.hir["question"] if h[4] == b.owner
                    and h[2] <= c.site["line"] <= h[3]) != tuple(c.site["span"])):
        return
    ok, err, _ = arms
    leave = transfer(b, c, err, case, n)
    if leave:
        return c, case, [maker, arg, j, *via, *ok, *err, *leave]


def closing(b, n):
    """A drop must be live and flow directly into this binding's storage end."""
    e = b.events[n]
    if e["k"] == "ScopeEnd":
        if endpoint(b, n):
            return n, []
        return
    bb = b.blocks[e["at"][0]]
    runtime = only(b.peers(e["at"], "RuntimeDrop"))
    if (not e["normal"] or runtime is None or b.events[runtime]["guard"]
            or not bb["real"] or bb["cleanup"] or e["at"] != bb["end"]
            or [z for z in bb["targets"] if not b.blocks[z[0]]["cleanup"]] != [e["normal"]]
            or not e["drop_live"] or not b.v[e["place"]["local"]]["needs_drop"]):
        return
    end = only(b.peers(e["normal"], "ScopeEnd", e["place"]))
    if end is None:
        # A closure parameter enters initialized. It has no StorageDead.
        a, z = b.site(n)["span"]
        if (not b.v[e["place"]["local"]]["arg"] or b.raw["kind"] != "Closure"
                or not only(r for r in b.d.hir["block"] if r[0] < a < r[1] == z
                            and r[0] >= b.raw["source"]["span"][1])):
            return
    elif not endpoint(b, end) or b.site(end)["span"] != b.site(n)["span"]:
        return
    if (b.site(n)["callsite"] != b.site(n)["span"] or b.site(n)["macros"]
            or b.site(n)["lowering"]):
        return
    graph = {v["bb"]: v for v in b.raw["runtime_graph"]}
    part = retained(b, n, graph)
    if part == ("whole", [runtime]) and not b.events[runtime]["fields"]:
        return end, part[1]


def attached(b, l, m):
    key = m.binding
    if (m.role != "dot" or m.end != m.line or m.endpoints != (m.handle, None)
            or not key or key not in b.d.declared[m.handle] or key.name != b.root(l)
            or not (label := column(b, l, m))
            or b.d.by_definition.get((b.body, key.start, key.stop)) != key):
        return
    # Closure patterns can include a binding modifier in the MIR
    # name span. Require the unique linked token within that span.
    token = only(h[:2] for h in b.d.hir["definition"] if h[4] == b.owner and h[-1] == key.name
                 and key.start <= h[0] < h[1] <= key.stop)
    if (token and token in b.d.tokens[m.handle]
            and only(h for h in b.d.hir["binding"] if h[:2] == token and h[4] == key.name)):
        return label


def failure_lane(b, m, c):
    # The HIR owner of a closure is the outer item. Check the actual
    # lowerings in that owner, including any enclosing condition.
    a, z = c.site["span"]
    inner = only(h for h in b.d.hir["lowered"] if h[4] == b.owner and h[7:9] == (a, z)
                 and h[-2:] == ("question", "Break"))
    if (not inner or inner[:2] != (z-1, z) or inner[9:11] != (m.line, m.line)
            or b.d.stroke_lanes.get(m.id, m.lane) != m.lane):
        return False
    if not m.lane:
        return True
    *outer, last = m.lane.split("/")
    if last != f"{inner[5]}.{inner[6]}" or len(outer) > 1:
        return False
    if not outer:
        return True
    leg = b.d.legs.get((b.owner, outer[0]))
    return (leg and outer[0].endswith(".0") and leg[-1] == "if"
            and leg[8] <= a < z <= leg[9] and leg[10] <= m.line <= leg[11])


def receipt(b, n, c, case, w, ret, drop, t):
    m = t.m
    e = b.events[n]
    l = e["place"]["local"]
    if (m.line != c.site["line"] or not (label := attached(b, l, m))
            or not failure_lane(b, m, c)):
        return
    name = quote(label)
    full, brief = name + " goes out of scope[.]", name + " (?:leaves|goes out of) scope[.]"
    if drop:
        if not m.lane or not b.reaches(w, n):
            return
        full, brief = [full, "Its resource is dropped[.]"], [brief, "Resource dropped[.]"]
        why = "retained destruction on question failure"
    elif b.d.before_binding(m.binding, tuple(b.events[ret]["at"])):
        if (not any(u[:3] == ("variant", "Continue", case[2])
                    for u in outcomes(b, b.events[w]["at"][0])) or b.reaches(w, ret)):
            return
        full = "execution leaves this scope without initializing " + name + "[.]"
        brief = "scope ends without initializing " + name + "[.]"
        why = "question failure before initialization"
    elif m.lane and b.reaches(w, ret):
        why = "storage ends on question failure"
    else:
        return
    hit = t.match(full, brief, context=qualifier(b, n, distinguish=True))
    header = agreement(t, hit)
    if (header and header.endswith(("? fails, ", "? takes the early exit, "))
            and not any(i != n and b.events[i]["k"] == b.events[n]["k"]
                        and b.events[i]["place"] == e["place"] and check_path(b, i, m, header)
                        for i in b.users[l])):
        return hit, why


def run(b):
    for n in b.kind["DropSite"] + b.kind["ScopeEnd"]:
        if b.rows[n]["rule"] or b.reasons[n]:
            continue
        p = b.events[n]["place"]
        l = p["local"]
        w = only(b.defs[l])
        if b.v[l]["arg"] and not b.defs[l]:
            w = only(b.peers([0, 0], "Parameter", p))
        if (w is None or not b.root(l) or p["projection"] or b.events[w]["place"] != p
                or not b.v[l]["user"] or b.v[l]["guard_ref"] or not b.blocks[b.events[n]["at"][0]]["real"]
                or not b.v[l]["arg"] and erased(b.events[w]["type"] or "") != b.v[l]["ty"]
                or not (proof := branch(b, n)) or not (close := closing(b, n))):
            continue
        c, case, via = proof
        end, runs = close
        item = only(h for t in b.participants[l]
                    if (h := receipt(b, n, c, case, w, via[-1], bool(runs), t)))
        if item:
            hit, why = item
            b.record([n, *runs], [hit], why, via=[w, *via] + ([end] if runs and end is not None else []))
