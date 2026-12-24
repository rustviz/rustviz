"""Probe the individual operands without running any program.

Usage: python3 -IB expression_controls.py OUT SCRATCH
The two reader examples are also part of the entrance controls.
"""

from pathlib import Path
import json, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from arm_controls import tests, check, results, out

src = (tests / "rare/inside_strokes.rs").read_text()
check(
    "read_before_borrow",
    src,
    "&mut n,",
    "{ let _ = core::hint::black_box(&n); &mut n },",
)
check(
    "read_during_borrow",
    src,
    "7,",
    "{ let _ = core::hint::black_box(&n); 7 },",
    "E0502",
)
check(
    "read_other", src, "p.other.len(),", "{ let _ = p.other.as_str(); p.other.len() },"
)
check(
    "read_part",
    src,
    "p.other.len(),",
    "{ let _ = p.first.as_str(); p.other.len() },",
    "E0382",
)
check("read_whole", src, "p.other.len(),", "{ let _ = &p; p.other.len() },", "E0382")
check("reserved_read", src, "v.len(),", "{ let _ = v.capacity(); v.len() },")
check("reserved_write", src, "v.len(),", "{ v.clear(); v.len() },", "E0499")

src = (tests / "learner/box_list_push_front.rs").read_text()
marker = "Box::new(self)"
check("before_box", src, marker, "{ let _ = self.len(); Box::new(self) }")
check(
    "after_box", src, marker, "{ let b=Box::new(self); let _=self.len(); b }", "E0382"
)
src = (tests / "aggregate_operand_loans_1657.rs").read_text()
marker = "{ b = 2; &b },"
check("before_shared", src, marker, "{ b = 2; b = 3; &b },")
check(
    "after_shared",
    src,
    marker + "\n        p,",
    marker + "\n        { b = 3; p },",
    "E0506",
)
out.mkdir(exist_ok=True, parents=True)
(out / "expression-controls.json").write_text(
    json.dumps(results, indent=2, sort_keys=True) + "\n"
)
print(
    "Expression controls", len(results), "accepted", sum(x["accepted"] for x in results)
)
