"""Check both arms reaching a common loop exit. Same arguments as operations.py."""

from pathlib import Path
from copy import deepcopy
import sys
import json

sys.path.insert(0, str(Path(__file__).resolve().parent))
import operations as probes


def test(text):
    positions = probes.census(probes.compile_copy("syntax", text))
    marked, changes = probes.mark(text, positions)
    (original,) = probes.compile_copy("table", text)
    (copy,) = probes.compile_copy("marked", marked)
    lookup = probes.mapping(changes)

    def compare(candidate):
        base = deepcopy(original)
        hits, error = probes.align(base, candidate, lookup, source=(text, ()))
        return base, hits, error

    base, hits, error = compare(copy)
    assert error is None, error
    offsets = [n for n in positions if text[n:].startswith(b"continue")]
    assert len(offsets) == 2
    a, b = sorted(offsets)
    assert hits[a] == hits[b] and base["outcomes"][a] != base["outcomes"][b]
    other = deepcopy(copy)
    # The two edges of the same switch reach the same instruction.
    # Exchanging just these edges leaves the unlabelled graph intact.
    (both,) = [
        row
        for row in other["points"]
        if len(row[-1]) == 2
        and {lookup(other["points"][n][0][0])[0] for n in row[-1]} == {a, b}
    ]
    errors = {}
    both[-1].reverse()

    def reject(label, altered):
        _, _, error = compare(altered)
        assert error, label
        errors[label] = error[0]

    reject("opposite outcome", other)
    [jump] = [n for n in copy["gotos"] if lookup(copy["points"][n][0][0])[1] == a]
    other = deepcopy(copy)
    other["gotos"].remove(jump)
    reject("not a jump", other)
    other = deepcopy(copy)
    other["points"][jump][2].append("Move")
    reject("jump has an operand", other)
    other = deepcopy(copy)
    other["points"][jump][3].append(0)
    reject("two successors", other)
    other = deepcopy(copy)
    other["points"][jump - 1][2] = ["Mention"]
    reject("wrong marker instruction", other)
    return {"outcomes": [base["outcomes"][at] for at in (a, b)], "rejected": errors}


def main():
    results = {
        k: test(Path(path).read_bytes())
        for k, path in probes.files.items()
        if k.startswith("both_") and Path(path).read_text().count("continue") == 2
    }
    assert results
    (probes.out / "splits.json").write_text(json.dumps(results, indent=2) + "\n")
    print(
        len(results),
        "sets checked,",
        sum(len(v["rejected"]) for v in results.values()),
        "mutations rejected",
    )


if __name__ == "__main__":
    main()
