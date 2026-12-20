"""Read the storage cut of one reborrow through an anonymous mutable reference.

An indexed region containing both sides of a real edge does not prove the
kill. Require the matching BorrowSet difference and the compiler's storage
event. The receipt identifies the reborrow, not a release of its lender.
"""
from collections import defaultdict
from html import unescape

from rv3_borrows import issue_store, issued, erased
from rv3_contact import column
from rv3_link_o_projections import binding
from rv3_link_o_tracking import tracked
from rv3_link_prepared_refs import anchored
from rv3_link_updates import dot
from rv3_observe import only
from rv3_paths import outcomes, check_path, written_row
from rv3_receipts import binding_end

FULL = "Rust stops tracking this reborrow through the temporary reference."
SHORT = "Tracking through the temporary reference ends."
COMPACT = "Tracking through the temporary ends."
LIVE = "The reborrow’s lifetime continues."
FORMS = (((FULL, LIVE), (SHORT, LIVE)), ((SHORT, LIVE), (SHORT, LIVE)))
TIGHT = (((COMPACT, LIVE), (COMPACT, LIVE)),)


def actual(b, i):
    s = b.site(i)
    k, r = b.events[i]["at"]
    block = b.blocks[k]
    return (b.rows[i]["lane"] == "normal" and not s["macros"] and not s["lowering"]
            and s["span"] == s["callsite"] and block["real"] and not block["cleanup"]
            and block["checked"] and block["checked_targets"] == block["targets"]
            and 0 <= r <= block["end"][1])


def transfer(b, n):
    e = b.events[n]
    p = e["place"]
    l = p["local"]
    v = b.v[l]
    if (not b.scratch(l) or p["projection"][:1] != ["deref"] or not v["ref"]
            or v["immutable_ref"] or v["copy_type"] or not v["ty"].startswith("&mut ")
            or e["loan"] is None or not actual(b, n) or b.site(n).get("ends_slot") != l
            or e["imaginary"] or e["successor"] != [e["at"][0], e["at"][1] + 1]
            or not any(u == e for u in b.raw["events"])):
        return
    i = only(j for j in b.kind["Borrow"] + b.kind["Reservation"] if b.events[j]["loan"] == e["loan"])
    if i is None or b.events[i]["k"] != "Borrow" or not actual(b, i):
        return
    q = b.events[i]
    a = issue_store(b, i)
    if (a is None or issued(b, a) != i or q["place"] != p or not actual(b, a)
            or q["store"]["projection"] or q["store"]["local"] in (0, l)
            or b.site(a) != b.site(i) or b.events[a]["successor"] is not None
            or not any(u == q for u in b.raw["events"]) or not tracked(b, i, n)
            or any(r == q["loan"] and pt in (q["at"], e["at"], e["successor"])
                   for pt, r in b.raw["region_exits"])):
        return
    dest = b.v[q["store"]["local"]]
    if (dest["ty"] != erased(b.events[a]["type"]) or not dest["ref"] or dest["arg"]
            or dest["guard_ref"] or dest["static"] or dest["needs_drop"]):
        return
    if p["projection"] == ["deref"]:
        expected = ("&" if q["kind"] == "Shared" else "&mut ") + v["ty"][5:]
        if dest["ty"] != expected or q["fields"]:
            return
    if q["at"][0] == e["at"][0] and not q["at"][1] < e["at"][1]:
        return
    return i, a


def required(b, i):
    decisions = outcomes(b, b.events[i]["at"][0])
    visible = []
    for case in decisions:
        _, _, split, leg, _ = case
        block = b.blocks[split]
        if not block["checked"] or block["checked_targets"] != block["targets"]:
            return
        others = [b.blocks[k] for k, _ in block["targets"] if k != leg]
        # The only alternative was a jump into the assertion reporter.
        if (len(others) == 1 and others[0].get("panic_target") == "AssertFailed"
                and others[0].get("failure_macro") in ("assert_eq_macro", "assert_ne_macro")
                and others[0].get("callee") == "core::panicking::assert_failed"
                and all(b.blocks[k]["cleanup"] for k, _ in others[0]["targets"])):
            continue
        visible.append(case)
    return visible


def attached(b, t, l, i, *, field=False):
    m = t.m
    if m.role != "dot" or m.end != m.line or m.endpoints != (m.handle, None):
        return
    head = only(h for h in b.d.panel.iter() if h.get("data-rv-kind") == "header"
                and h.get("data-hash") == m.handle)
    node = only(z for z in b.d.panel.iter() if z.get("data-rv-id") == m.id)
    if (head is None or node is None or head.get("transform") or node.get("transform")
            or not m.symbols[0] or m.symbols != (head.get("data-rv-var"), "")
            or node.get("data-hash") != m.handle or node.get("data-rv-var") != m.symbols[0]
            or node.get("data-rv-to") or node.get("data-rv-kind") != m.role
            or b.d.physical.get(int(node.get("data-rv-line", 0))) != m.line):
        return
    centre = only(z for z in node.iter() if z.get("cx") and z.get("cy"))
    if (centre is None or centre.get("transform") or float(centre.get("cy")) + 5 != b.d.baselines.get(m.line)
            or not m.lane and float(centre.get("cx")) != b.d.axes.get(m.handle)):
        return
    if (not m.hit or not dot(b, i, m) or not binding(b, m.binding, l)
            or not anchored(b, m) or m.binding not in b.d.declared[m.handle]
            or b.d.stroke_lanes.get(m.id, "") != m.lane):
        return
    return column(b, l, m, field=field)


def citation(b, i, n, t, first, forms, *, inherit=False):
    """Both displayed clauses on the same dot, with the very same guard."""
    need = required(b, i)
    if need is None or required(b, n) != need:
        return
    tag = only(el for el in b.d.panel.iter() if el.get("data-rv-id") == t.m.id)
    if tag is None or [unescape(tag.get("data-tooltip-" + attr, "")) for attr in ("text", "brief")] != t.m.words:
        return
    def locate(seq, lead, tail, attr):
        lines = [line for _, line in seq]
        at = only(k for k, line in enumerate(lines) if line == lead
                  and lines[k+1:k+1+len(tail)] == list(tail))
        if (at is None or lines.count(lead) != 1 and not need or any(seq[at+j][0] or lines.count(s) != 1 for j, s in enumerate(tail, 1))
                or " ".join(tail) not in unescape(tag.get("data-tooltip-" + attr, ""))):
            return
        head = seq[at][0]
        if inherit and not head:
            head = next((cue for cue, _ in reversed(seq[:at]) if cue), "")
        if (bool(head) != bool(need) or head == "On this path, "
                or len(need) > 1 and head.count(" and ") + 1 != len(need)
                or not check_path(b, i, t.m, head) or not check_path(b, n, t.m, head)):
            return
        return head, [at+1, len(tail)]
    for full, short in forms:
        x = locate(t.words[0], first[0], full, "text")
        y = locate(t.words[1], first[1], short, "brief")
        if x and y and x[0] == y[0]:
            return t.target, x[1], y[1]


def named(b, n, i, a):
    q = b.events[i]
    l = q["store"]["local"]
    if q["at"][0] != b.events[n]["at"][0] or not b.root(l) or not b.v[l]["user"]:
        return
    how = "an immutable" if q["kind"] == "Shared" else "a mutable"
    for t in b.participants[l]:
        m = t.m
        bound = binding_end(b, i, m.binding)
        if not bound or bound != written_row(b, n):
            continue
        where = i if m.line < bound else n
        label = attached(b, t, l, where)
        if not label:
            continue
        if where == i:
            end = f" once the let ends on L{bound}."
            first = f"{label} holds {how} reference{end}", f"{label} gets {how} reference{end}"
        else:
            first = f"{label} now holds {how} reference.", f"{label} gets {how} reference."
        if hit := citation(b, i, n, t, first, FORMS):
            yield hit, [i, a]


def run(b):
    if not any("through the temporary" in t.m.words[0] for t in b.by_target.values()):
        return
    uses = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        if b.rows[n]["rule"] or b.reasons[n] or not (chain := transfer(b, n)):
            continue
        i, a = chain
        matches = list(named(b, n, i, a))
        if len(matches) == 1:
            hit, via = matches[0]
            uses[hit[0], *hit[1], *hit[2]].append((n, hit, via))
    for claimed in uses.values():
        if len(claimed) == 1:
            n, hit, via = claimed[0]
            b.record([n], [hit], "intermediate reference leaves storage inside the indexed region", via=via)
