"""A private success value is inspected after the copy from a named ?.

The copy clause accounts for a read and its single unnamed result.
The later switch or address is evidence that this slot is the one
being inspected. Neither that later use nor a named store is claimed.
"""
from rv3_arguments import sole
from rv3_borrows import erased
from rv3_link_index_receivers import same_loan
from rv3_link_issuance import reference
from rv3_link_payloads import agreement
from rv3_link_phases import input_call
from rv3_link_question_fields import copied
from rv3_observe import only
from rv3_paths import outcomes


def inspect_result(b, w):
    a = b.events[w]
    v = b.v[a["place"]["local"]]
    j = sole(b, w)
    if (j is None or b.definition(j) != w or v["source"] != b.site(w) or v["user"]
            or v["arg"] or v["static"] or v["guard_ref"] or a["repr"]["glue"]
            or a["auto_ref"] or a["ignored_let"] or a["constant"]):
        return
    u = b.events[j]
    block = b.blocks[u["at"][0]]
    if (u["place"] != a["place"] or u["fields"] or b.site(j)["line"] != b.site(w)["line"]
            or not block["real"] or u["at"][0] != a["at"][0] or u["at"] <= a["at"]):
        return
    if u["k"] == "Borrow":
        put = reference(b, j)
        if (put is None or u["kind"] != "Shared" or u["loan"] is None or not same_loan(b, u)
                or b.site(put) != b.site(w) or b.site(j) != b.site(w) or not b.events[put]["auto_ref"]
                or erased(b.events[put]["type"]) != "&" + v["ty"]):
            return
        m = sole(b, put, {"Move"})
        if m is None or not b.events[m]["move_out"] or not b.events[m]["copy_type"]:
            return
        c = input_call(b, put, m)
        if (c and c.block is block and c.block.get("method") and c.written[-1] == "method"
                and c.args == {1: m} and c.block["arguments"] == [b.site(w)]
                and b.events[m]["at"] == block["end"] and b.events[c.result]["successor"]):
            return [j, put, m, c.result]
    elif (u.get("op") == "SwitchInt" and block.get("tested") == a["place"]
          and u["at"] == block["end"] and not u["ordinal"] and u["copy_type"] and u["type"] == v["ty"]
          and b.rows[j]["rule"] == "C8" and bool(u["move_out"]) == (u["k"] == "Move")):
        branch = only(block.get("switch", ()))
        if (branch and branch[0] == "0" and branch[1] != block["otherwise"]
                and block["targets"] == [[branch[1], 0], [block["otherwise"], 0]]):
            return [j]


def proofs(b):
    for k in b.kind["CallResult"]:
        bb = b.events[k]["at"][0]
        if b.blocks[bb].get("lang") != "TryBranch" or not (data := copied(b, k)):
            continue
        r, w, refs, via = data
        a, z = b.site(w)["span"]
        line = b.site(w)["line"]
        if (only(h for h in b.d.hir["question"] if h[4] == b.owner and h[:2] == (a, z))
                != (a, z, line, line, b.owner)):
            continue
        if (any(b.rows[j]["rule"] or b.reasons[j] for j in (r, w)) or not (use := inspect_result(b, w))
                or b.events[r]["move_out"] or b.events[r]["ordinal"]
                or b.events[w]["at"] != b.events[r]["at"]):
            continue
        # All four clauses must describe the same branch history.
        t = b.by_target[refs[0][0]]
        prior = [v[1] for v in outcomes(b, bb)]
        cues = {(): "", ("Some",): "When Rust matches Some, ",
                ("Continue",): "When ? succeeds, ", ("Continue", "Continue"): "After two ? operations succeed, "}
        if (tuple(prior) not in cues or agreement(t, refs[0]) != cues[tuple(prior)]
                or t.m.lane or t.m.id in b.d.stroke_lanes):
            continue
        yield [r, w], refs, via + use, use


def question_inspections(b):
    for ids, refs, via, _ in proofs(b):
        b.record(ids, refs, "private success copy before a switch or receiver borrow", via=via)
