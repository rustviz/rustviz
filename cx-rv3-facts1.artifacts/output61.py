"""Render the program index for the CP60 to CP61 changes.
Combine only the viewer reorders with exactly unchanged timeline hashes.
"""
import csv,sys,os
from pathlib import Path
from collections import Counter,defaultdict
from read import get

base=Path(os.environ['RUNDIR'])/"big"
left,right,stem=sys.argv[1:]
named={}
for file in ("combos/btree_prune_one_child_drop_flag","combos/closure_inside_match_guard_borrows_pattern_binding",
             "combos/list_continue_after_reinit","match_guard_borrow","shadow_match_arm","generated/variant_arms"):
    named[file+".rs"]="Place the guard restriction on its attempted arm before the release. Keep the outcomes separate and remove the misplaced restriction from the resuming arm."
for file in ("combos/enum_guard_before_range_arm","combos/guard_on_or_pattern_runs_per_alt","p4_arm_identity","p4_arm_review"):
    named[file+".rs"]="State the guard restriction before release on the carrying arm and keep the move after that restriction."
for file in ("combos/btree_prune_one_child_drop_flag","combos/enum_guard_before_range_arm","generated/variant_arms"):
    named[file+".rs"]+=" This also changes clause order at the joined move."
named["combos/closure_inside_match_guard_borrows_pattern_binding.rs"]+=" The proof list for the branch join changes without changing the join text."
named["box_payload_whole_move_898.rs"]="The borrow and its two possible releases belong to the x if x.1 == 1 arm after the tuple pattern (s, 0) fails. Two b2 dots become one on the attempted arm, retaining the move and allocation. One duplicate move token removed in the flag-off drawing."
named["match_guard_lends_mut_248.rs"]="push returns before len borrows v. Move the len end after its issue on the shared pointer."
named["match_guard_let_chain.rs"]="Place the dots and calls for words and s and the arrow origin on the guard with words.last() and check(&s). Read its borrow before its end. The two s ownership spans now use arm-qualified Holding captions instead of Access, including four side captions."
named["rv3_call_holder_review.rs"]="Attach the guard for r to the attempted Right arm and state its two same-row releases together before copying the reference."
groups=defaultdict(list)
for x in csv.DictReader((base/(stem+"-delta.tsv")).open(),delimiter="\t"):
    groups[(x["suite"],x["program"])].append(x)

w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
w.writerow(["suite","program","changed observations","cause","marks"])
unchanged=set()
for (suite,name),rows in sorted(groups.items()):
    assert suite!="book"
    prefix={"examples":"examples-","generated":"generated-"}.get(suite,"")
    before,after=(get(base/("hit-"+prefix+t)/(name+".z")) for t in (left,right))
    if before["hash"]==after["hash"]:
        assert name not in named and all(r["change"]=="permutation" for r in rows)
        reason="Shared call and dot already refer to one borrow on the same path. Show the issue before its matching return in both styles. No panel change."
        unchanged.add(name)
    else:
        reason=named.pop(name)
    w.writerow([suite,name,dict(Counter(x["change"] for x in rows)),reason,
                " | ".join(r["mark"] for r in rows)])
assert not named,named
print(len(groups),"changed inputs,",len(unchanged),"viewer alone,",sum(map(len,groups.values())),"changed observations",file=sys.stderr)
