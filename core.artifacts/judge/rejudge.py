"""Reconsider questions in the frozen review using only independent witnesses.

The original trace, judgments, translation, first match and ten proofs are
read-only. Recheck all earlier rules with every new one. A judgment without
a matching proof stays in review. Mutations must stay in review as well.
"""

import sys, os, json
from collections import Counter, defaultdict
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

sys.path.insert(0, str(Path(__file__).parent.resolve()))
from evidence import Page
import temporary, calls, boxes, function_pointer, arm, patterns, operations, choice, landing

rules = [
    temporary,
    calls,
    boxes,
    function_pointer,
    arm,
    patterns,
    operations,
    choice,
    landing,
]
root = Path(sys.argv[1])
end = int(sys.argv[2]) if len(sys.argv) > 2 else len(rules)
assert 1 <= end <= len(rules)
rules = rules[:end]
sources = json.loads((root / "sources.json").read_bytes())


def judge(question):
    for rule in rules:
        proof = rule.prove(question)
        if proof:
            return rule, proof
    return None, None


def run(args):
    k, items = args
    page = Page(root, k, sources[k])
    changes = []
    both = []
    count = Counter()
    examples = {}
    for i, rec, r in items:
        x = page.question(i, rec, r)
        if not x:
            continue
        rule, proof = judge(x)
        if rule is None:
            revision = patterns.revision(x) if patterns in rules else None
            if revision is None:
                continue
            x, expected = revision
            rule, proof = judge(x)
            assert rule is patterns and proof == expected
            both.append((i, proof))
        else:
            changes.append((i, rule.title, proof))
        trials = 0
        for kind, y in rule.plant(x, proof):
            assert y != x
            other, incorrect = judge(y)
            assert other is None, (
                k,
                x.mid,
                x.value,
                kind,
                y.value,
                other.title,
                incorrect,
            )
            trials += 1
            tag = rule.title + " / " + kind
            count[tag] += 1
            examples.setdefault(tag, [k, i, x.mid, x.value, y.mid, y.value])
        assert trials > 0
    return k, changes, count, examples, both


def main():
    jobs = defaultdict(list)
    records = []
    frozen = Counter()
    with (root / "instruction-proof.jsonl").open() as raw, (
        root / "trace.jsonl"
    ).open() as trace:
        for i, (line, detail) in enumerate(zip(raw, trace, strict=True)):
            rec = json.loads(line)
            records.append(rec)
            if rec[0] == "review":
                r = json.loads(detail)
                assert r["file"] == rec[2] and r["id"] == rec[3] and r["why"] == rec[7]
                jobs[rec[2]].append((i, rec, r))
                frozen[rec[2]] += 1
    before = json.loads((root / "instruction-proof.json").read_bytes())["cases"]
    assert [frozen.total(), len(frozen)] == before["review"]
    changes = {}
    both = {}
    tests = Counter()
    pages = defaultdict(set)
    examples = {}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k, revised, count, planted, mistaken in pool.map(
            run, jobs.items(), chunksize=6
        ):
            for i, label, proof in revised:
                assert i not in changes
                changes[i] = (label, proof)
            both.update(mistaken)
            tests.update(count)
            for tag in count:
                pages[tag].add(k)
            for t, d in planted.items():
                examples.setdefault(t, d)
    stats = defaultdict(Counter)

    def add(name, row):
        stats[name][row[2]] += 1

    stem = "review" + str(end)
    with (root / (stem + ".jsonl")).open("w") as out:
        for i, rec in enumerate(records):
            if i in changes:
                name, witness = changes[i]
                add("confirmed by " + name, rec)
                add("resolved " + rec[1], rec)
                rec = ["measurement", name, *rec[2:-1], witness]
            elif rec[0] == "review":
                if i in both:
                    rec[-1] = dict(
                        frozen=rec[-1],
                        revised="E0382 instead of available or not yet initialized",
                        evidence=both[i],
                    )
                    add("wrong on both sides", rec)
                add("review " + rec[1], rec)
                add("review", rec)
            else:
                add("original proofs", rec)
            print(json.dumps(rec, ensure_ascii=False, separators=(",", ":")), file=out)
    assert len(records) == before["all"][0]
    assert set(changes).isdisjoint(i for i, q in enumerate(records) if q[0] != "review")
    assert stats["review"].total() + len(changes) == before["review"][0]
    assert not set(changes).intersection(both)
    counts = {k: [v.total(), len(v)] for k, v in stats.items()}
    plants = {k: [v, len(pages[k])] for k, v in tests.items()}
    summary = dict(
        raw=before["all"],
        matched=json.loads((root / "accounted.json").read_bytes())["cases"]["review"],
        frozen=before["review"],
        cases=counts,
        planted=plants,
        examples=examples,
    )
    (root / (stem + ".json")).write_text(
        json.dumps(summary, ensure_ascii=False, indent=2) + "\n"
    )
    print(
        root.name,
        stem,
        "raw / matched / frozen / repaired",
        before["all"],
        summary["matched"],
        before["review"],
        counts.get("review", [0, 0]),
    )
    if both:
        print(
            root.name, "retained in review after E0382", counts["wrong on both sides"]
        )
    for group in ("confirmed by ", "review "):
        print(
            root.name,
            group,
            ", ".join(
                f"{s[len(group):]} {n}/{p}"
                for s, (n, p) in sorted(counts.items(), key=lambda a: -a[1][0])
                if s.startswith(group)
            ),
        )
    print("planted and caught", tests.total(), dict(plants))


if __name__ == "__main__":
    main()
