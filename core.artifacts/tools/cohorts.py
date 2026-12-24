"""Require the entire original comparison AND all additional test programs."""

import json
import sys
from pathlib import Path

base, current, extra = map(Path, sys.argv[1:])
root = Path(__file__).resolve().parents[2]
tests = root / "rustviz-plugin" / "tests"


def programs(folder):
    src = json.load(open(folder / "sources.json"))
    total = json.load(open(folder / "summary.json"))
    assert total["statuses"] == {"ok": len(src)}
    assert len(src) == len(set(src.values()))
    assert set(src) == {f.name[:-8] for f in (folder / "pages").glob("*.json.gz")}
    return src


original = programs(base)
same = programs(current)
additional = programs(extra)
assert original == same
added = {str(f) for f in (tests / "rare").rglob("*.rs")}
assert set(additional.values()) == added
assert set(same.values()).isdisjoint(added)
suite = {str(f) for f in tests.rglob("*.rs")}
seen = {s for s in same.values() if Path(s).is_relative_to(tests)}
assert seen | added == suite
print(
    current.name,
    "programs in the original cohort",
    len(same),
    "additional",
    len(added),
    "total",
    len(added) + len(same),
)
