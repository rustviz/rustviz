"""Audit four L54 credits on CP57, preserving the strict same-build check.

Run in the l58init checkout with the same arguments as integrated-evidence.
Both original and current SVGs and hit maps must be available.
"""
from pathlib import Path
from observe_case import rb, base

code = Path(__file__).with_name("integrated-evidence.py").read_text()
exec(code[:code.index("assert local==expected")])
end = "stored_borrow_end_in_arms_997.rs"
copy = "stored_borrow_holder_copy_or_arm_997.rs"
pairs = {(end,11,29): [(474,474),(566,567),(564,565)],
         (end,13,30): [(488,488),(600,602),(599,601)],
         (copy,11,43): [(536,536),(665,666),(657,658)],
         (copy,11,56): [(535,535),(659,660),(656,657)]}
assert {k for k in expected if local.get(k)!=expected[k]}==set(pairs)
for key, changes in pairs.items():
    before, after = [rb.Drawing(base/tag, base/tag/(key[0]+".z")) for tag in ("v57b","v58g")]
    assert before.source==after.source
    cites=[c for claim in expected[key]["claims"] for c in claim["cites"]]
    for c, (old,new) in zip(cites,changes,strict=True):
        assert c["target"]==old
        m=before.marks[old]
        assert m.hit and m==after.marks[new]
        assert before.marks.count(m)==after.marks.count(m)==1
        assert m.id==c["id"] and m.hit==c["hit"]
        print(key, old, new, m)
        c["target"]=new
assert local==expected and observed==expected_rows
print("Exact after eight independently checked changes of index", len(local))
