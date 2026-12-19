"""Corrupt a citation or one of its prerequisite compiler observations.

Read the exact cached raw export and pointer results, throwing away the
result of every inference before each trial. Check that the targeted
occurrence no longer has *any* link, even with other readers enabled.
"""
import collections
import copy
from dataclasses import replace
import hashlib
import os
from pathlib import Path
import sys
from types import SimpleNamespace

sys.path.insert(0, "scripts")
import rv3_readback as rb
from rv3_observe import Body, pointer_targets

run = Path(os.environ["RUNDIR"])
root = run / "big"
rb.args = SimpleNamespace(view=root, work=root/"inspect", tests=Path("rustviz-plugin/tests"),
    combos=run/"dirs/task/ref/combos/programs", generated=root/"generated", examples=root/"examples")
rb.driver = hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
rb.viewer = rb.digest(Path("rustviz-lib/src/helpers.js").read_bytes())
counts = collections.Counter()
cache = root / sys.argv[1]


def examine(name, body, n):
    d = rb.Drawing(cache, cache / (name + ".rs.z"))
    marks = d.marks
    raw = d.bodies[body]

    def observe(events=raw, visible=marks):
        d.marks = visible
        d.bodies[body] = events
        d.departures = {}
        b = Body(d, events, list(pointer_targets(d)))
        b.prove()
        return b

    b = observe()
    print(name, body, n, [b.conclusions[k] for k in b.reasons[n]], flush=True)
    assert b.reasons[n]
    counts["positive"] += 1
    ix, citations, what = b.conclusions[b.reasons[n][0]]
    assert n in ix and not b.rows[n]["rule"]

    def checked(z, kind, selected=n):
        if z.reasons[selected]:
            raise AssertionError((name, body, selected, kind, [z.conclusions[k] for k in z.reasons[selected]]))
        counts[kind] += 1

    for number, *bounds in citations:
        m = marks[number]

        def altered(**updates):
            return observe(visible=[replace(t, **updates) if t is m else t for t in marks])

        for style in range(2):
            first, size = bounds[style]
            for index in range(first, first+size):
                words = list(m.words)
                clauses = rb.clauses(words[style])
                clauses[index] = "Something else happened."
                words[style] = " ".join(clauses)
                checked(altered(words=words), "wording " + str(style))
        for key, val in [("line", 9999999), ("lane", "9999999.0"), ("hit", None), ("role", "title")]:
            checked(altered(**{key:val}), key)
        if m.binding:
            checked(altered(binding=replace(m.binding, body=9999999)), "owner")

    if not what.startswith("drop "):
        return
    at = b.events[n]["at"]
    for index, dtor in enumerate(raw["runtime"]):
        if dtor["cleanup"] or dtor["at"] != at:
            continue
        for key, new in (("place", dict(local=0,projection=[])), ("glue", False)):
            x = copy.deepcopy(raw)
            x["runtime"][index][key] = new
            checked(observe(x), "runtime " + key)
        x = copy.deepcopy(raw)
        x["runtime"].pop(index)
        checked(observe(x), "missing operation")
        if dtor["guard"]:
            x = copy.deepcopy(raw)
            flag = x["runtime"][index]["guard"]
            flag["on"], flag["off"] = flag["off"], flag["on"]
            checked(observe(x), "guard polarity")
        if dtor["variant_gate"]:
            for field in ("subject", "tags", "flag"):
                x = copy.deepcopy(raw)
                gate = x["runtime"][index]["variant_gate"]
                gate[field] = dict(local=0,projection=[]) if field == "subject" else [] if field == "tags" else 0
                checked(observe(x), "variant " + field)
    if what == "drop per scrutinee variant":
        for what_if in ("absent", "replace", "swap"):
            x = copy.deepcopy(raw)
            switch = next(q for q in x["runtime_graph"] if q["at"] == at and q["dispatch"])
            tags = switch["dispatch"]["tags"]
            if what_if == "absent":
                tags.pop()
            elif what_if == "replace":
                tags[0]["name"] = "OtherCase"
            else:
                tags[0]["target"], tags[1]["target"] = tags[1]["target"], tags[0]["target"]
            checked(observe(x), "tag " + what_if)
        for style in range(2):
            for left, right in (("For Two,", "For Other,"), ("second field", "first field"),
                                ("For Other, Rust drops this temporary.", ""),
                                ("skips", "drops"), ("For Ok,", "For Err,")):
                words = list(m.words)
                if left not in words[style]:
                    continue
                words[style] = words[style].replace(left, right)
                trial = altered(words=words)
                for event in ix:
                    checked(trial, "scrutinee words " + str(style), event)
    if what == "drop no runtime destructor":
        x = copy.deepcopy(raw)
        for op in x["events"]:
            if op["k"] == "DropSite" and op["at"] == at:
                op["drop_origins"] = [1]
        checked(observe(x), "drop origin")
    if what.startswith("drop allocation"):
        x = copy.deepcopy(raw)
        for block in x["runtime_graph"]:
            if block["op"] == "box" and block["at"] == at:
                block["box"]["place"] = dict(local=0, projection=[])
        checked(observe(x), "box receiver")


if "scrutinee" in sys.argv[2:]:
    for args in [
        ("rv3_temporary_places",27,18),
        ("scrutinee_temp_split_1386",23,97),
        ("edition2024/scrutinee_temp_split_chain_1386",5,55),
    ]:
        examine(*args)
if "drops" in sys.argv[2:]:
    for args in [
        ("adapter_loops_on_mut_1066",14,112),
        ("alias_d_tie",9,196),
        ("arm_value_after_early_exit_1501",3,22),
        ("branch_extended_temp_1397",9,68),
        ("branch_extended_temp_1397",25,25),
        ("cn1_census_producers",7,92),
        ("iflet_tuple_pattern",3,164),
        ("combos/const_bounds_in_range_and_or_patterns",6,27),
        ("box_contents_move",6,11),
        ("box_contents_maybe_moved_join_921",6,112),
        ("known_bugs/1595_struct_arm_parts_moved",13,15),
        ("or_pattern_different_places",3,55),
        ("combos/destr_assign_struct_rest_drops_ignored_rhs_field",12,30),
        ("arrow_heads_1316",12,17),
        ("arm_join_boundaries_1966",13,10),
        ("arm_join_boundaries_1966",13,11),
        ("arm_local_lender_outer_holder_1498",3,40),
        ("scrutinee_temp_split_1386",15,49),
        ("scrutinee_temp_split_1386",24,63),
        ("edition2024/scrutinee_temp_split_chain_1386",5,55),
        ("rv3_projection_identity",14,71),
    ]:
        examine(*args)
print(dict(counts), "negative tests", sum(counts.values()) - counts["positive"])
