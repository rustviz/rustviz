"""Reproduce the reader grammar after wording decisions 72 and 73.

Usage: python3 -IB reader_current.py DIR
Export RV_READER_72=DIR, then run DIR/reader_check.py or DIR/v2/reader_check.py.
Set RV_READER_73=1 and RV_READER_110=1 for the 93 approved forms.
Additionally set RV_READER_SIGNS=1 after the change to named signs.
The counting and hover checks validate these copies against the originals.
"""

import os
import sys
from pathlib import Path


def current(script):
    old = b"isn't mut, so you can't change it"
    new = b"isn't mut, so you can't reassign it or borrow it mutably"
    # Exactly one grammar entry, plus its three diagnostic messages.
    assert script.count(old) == 4 and not script.count(new)
    script = script.replace(old, new)
    for old, new, n in [
        (
            b"can read (?P<s2>{F}) but not change or move it",
            b"can only read (?P<s2>{F}) or borrow it immutably",
            2,
        ),
        (
            b"can read (?P<s2>{F}) here but not change or move it",
            b"can only read (?P<s2>{F}) or borrow it immutably here",
            2,
        ),
        (
            b"Until the guard is done, (?P<x>{F}) can't be changed",
            b"Until the guard is done, (?P<x>{F}) can't be reassigned or borrowed mutably",
            1,
        ),
    ]:
        assert script.count(old) == n and not script.count(new)
        script = script.replace(old, new)
    if os.environ.get("RV_READER_73"):
        for old, new in [
            (b"This line changes ", b"This line assigns to "),
            (b"This line may change ", b"This line may assign to "),
        ]:
            assert script.count(old) == 2 and not script.count(new)
            script = script.replace(old, new)
    if os.environ.get("RV_READER_110"):
        from release_grammar import apply

        return apply(script, bool(os.environ.get("RV_READER_SIGNS")))
    return script


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).parent))
    root = Path(__file__).resolve().parents[1] / "reader-check"
    for rel in ["reader_check.py", "v2/reader_check.py"]:
        target = Path(sys.argv[1]) / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(current((root / rel).read_bytes()))
