"""Deliberately corrupt compiler evidence at both ends of an evaluation.

Repeat the complete, unmodified check on the original evidence for each
control. Keep both the count of each planted change and the first example.
"""

import copy, gzip, json, sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from evaluations import Audit


def mutations(col, paths, part):
    ix, steps = part
    seen = set()
    for k, (p, j, ins, ex, pins) in enumerate(steps):

        def trial(action):
            seen.add(action)
            group = copy.deepcopy(part)
            return action, group, group[1][k]

        if pins and "missing pin" not in seen:
            n, g, s = trial("missing pin")
            s[4].pop()
            yield n, g, "pins changed before layout"
        if pins and "unintended duplicate" not in seen:
            n, g, s = trial("unintended duplicate")
            s[4].append(pins[0])
            yield n, g, "pins changed before layout"
        if j is not None and "wrong jump" not in seen:
            n, g, s = trial("wrong jump")
            s[1] = -1
            yield n, g, "unknown visit"
        for i, (prev, e, active) in enumerate(ins):
            if prev is None:
                kind = "missing incoming edge"
            elif len(ins) > 1:
                kind = "missing predecessor at join"
            else:
                kind = "missing step"
            if kind not in seen:
                n, g, s = trial(kind)
                s[2].pop(i)
                yield n, g, "operation input"
            if "wrong storage" not in seen:
                n, g, s = trial("wrong storage")
                s[2][i][2] = not active
                yield n, g, "operation input"
            if prev is not None and "predecessor after use" not in seen:
                n, g, s = trial("predecessor after use")
                s[2][i][0] = k
                yield n, g, "operation input"
        if ex and "missing exit" not in seen:
            n, g, s = trial("missing exit")
            s[3].pop()
            yield n, g, "operation exit"
        if not ex and "unearned exit" not in seen:
            n, g, s = trial("unearned exit")
            s[3].append(None)
            yield n, g, "operation exit"
        if k and "unreachable repeat" not in seen:
            n, g, s = trial("unreachable repeat")
            g[1].append(copy.deepcopy(s))
            yield n, g, "repeated or empty operation"


def go(where, out):
    stats = Counter()
    missed = []
    witnesses = {}
    for file in sorted((where / "pages").glob("*.json.gz")):
        page = json.load(gzip.open(file))
        for w in page["checks"]["witnesses"]:
            fail = set()

            def note(k, v=None):
                if k.startswith("error "):
                    fail.add(k[6:])

            audit = Audit(
                w,
                note,
                next(r for r in page["checks"]["rustc"] if r["body"] == w["body"]),
            )
            for c, paths in enumerate(w["paths"]):
                groups = w["evaluations"][c]
                audit.check(c, paths, groups)
                assert not fail, (file.name, w["body"], c, fail)
                for i, part in enumerate(groups):
                    for action, g, why in mutations(c, paths, part):
                        if stats[action] >= 100:
                            continue
                        fail.clear()
                        sample = list(groups)
                        sample[i] = g
                        audit.check(c, paths, sample)
                        evidence = [file.name, w["body"], c, part[0], why, sorted(fail)]
                        if why not in fail:
                            missed.append((action, evidence))
                        else:
                            stats[action] += 1
                        witnesses.setdefault(action, evidence)
                        fail.clear()
                        audit.check(c, paths, groups)
                        assert not fail, fail
        if len(stats) == 11 and min(stats.values()) >= 100:
            break
    print(where.name, dict(stats), len(missed), missed[:2])
    out.mkdir(parents=True, exist_ok=True)
    (out / "evaluation-controls.json").write_text(
        json.dumps(
            dict(rejected=stats, missed=missed, witnesses=witnesses),
            sort_keys=True,
            indent=2,
        )
        + "\n"
    )
    assert len(stats) == 11 and not missed


if __name__ == "__main__":
    go(*map(Path, sys.argv[1:]))
