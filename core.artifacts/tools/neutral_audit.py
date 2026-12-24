"""Extra spelling and certainty measurements across *all* usable pairs.

python3 -IB neutral_audit.py CACHE OUT
The supplied verdicts are immutable. Keep the wider sensitivity count
separate. A difference can be a matter of sentence grouping on one dot.
"""

import os, sys, gzip, json, hashlib
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from neutral_causes import check, by_sentence, names


def props(dirname):
    return {
        r["prog_id"]: r
        for r in map(json.loads, gzip.open(dirname / "results.jsonl.gz"))
    }


def identical(records, other):
    a, b = records[-1], other[-1]
    return (a[0], a[1], a[2]) == (b[0], b[1], b[2])


def pair(kind, source, first, second, verdict):
    stats = Counter()
    proof = []
    left, right = [by_sentence(check.rc.parse_page(source, p)) for p in (first, second)]
    c1, r1, _ = left
    c2, r2, _ = right
    for key in sorted(c1.keys() | c2.keys(), key=str):
        word = key[4]
        event = names[int(word.split(".")[0])]
        a, b = c1[key], c2[key]
        if a == b:
            continue
        if word == "7.3":
            event = "caller result"
        flip = (a[0] - b[0]) * (a[1] - b[1]) < 0
        if flip:
            stats["certainty"] += 1
            stats["certainty of " + event] += 1
            if key[1] in ("call", "fn"):
                stats["certainty on call"] += 1
        if a.total() != b.total():
            stats["number of sentences"] += 1
            stats["number of " + event] += 1
        if word == "7.3" and max(a.total(), b.total()) > 1:
            stats["repeated returns"] += 1
        if flip or word == "7.3":
            proof.append((key, r1[key], r2[key]))
    return dict(kind=kind, counts=stats, proof=proof, status=verdict)


def job(spec):
    root, name, info = spec

    def load(k):
        return json.load(gzip.open(root / k / (name + ".json.gz")))

    result = {}
    original = None
    for k in ("prop3w1", "prop4w1", "prop5w1"):
        data = info[k]
        state = data["fmt_status"] if k == "prop3w1" else data["status"]
        if state not in ("pass", "violation"):
            continue
        records = load(k)
        if k == "prop3w1":
            a, b = records[-2:]
            assert a[2] == b[2] == "ok"
            result["width"] = pair(k, name, a[1], b[1], state)
        else:
            if original is None:
                original = gzip.open(root / "pages" / (name + ".svg.gz"), "rt").read()
            trial = records[-1]
            assert trial[2] == "ok"
            tag = data["kind"]
            key = "order" if k == "prop4w1" else "spelling"
            result[key] = pair(tag, name, original, trial[1], state)
            if k == "prop4w1":
                newer = info["prop4w2"]
                result[key]["second"] = newer["status"]
                result[key]["identical"] = identical(records, load("prop4w2"))
    return name, result


def main(root, out):
    tables = {k: props(root / k) for k in ["prop3w1", "prop4w1", "prop4w2", "prop5w1"]}
    keys = set(tables["prop3w1"])
    assert all(set(t) == keys for t in tables.values())
    jobs = [(root, k, {t: p[k] for t, p in tables.items()}) for k in sorted(keys)]
    counters = defaultdict(Counter)
    examples = defaultdict(dict)
    cases = defaultdict(list)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool, gzip.open(
        out / "extra-pairs.jsonl.gz", "wt"
    ) as fp:
        for k, result in pool.map(job, jobs, chunksize=6):
            for name, r in result.items():
                ctr = counters[name]
                ctr["all"] += 1
                ctr["original " + r["status"]] += 1
                if name == "order":
                    ctr["from " + r["status"] + " to " + r["second"]] += 1
                    ctr[
                        (
                            "identical input and output"
                            if r["identical"]
                            else "different between runs"
                        )
                    ] += 1
                if r["counts"]:
                    ctr["any change to event sentences"] += 1
                for metric in r["counts"]:
                    ctr[metric] += 1
                    if k.startswith("corpus__"):
                        ctr[metric + " in corpus"] += 1
                    if r["status"] == "pass":
                        ctr[metric + " in passing pair"] += 1
                    examples[name].setdefault(metric, k)
                if r["counts"].get("certainty"):
                    cases[name].append(k)
            print(
                json.dumps([k, result], ensure_ascii=False, separators=(",", ":")),
                file=fp,
            )
    counts = dict(counts=counters, examples=examples, certainty=cases)
    (out / "extra-pairs.json").write_text(
        json.dumps(counts, indent=2, sort_keys=True) + "\n"
    )
    for k, v in counters.items():
        print(
            k,
            {
                c: v[c]
                for c in (
                    "all",
                    "any change to event sentences",
                    "certainty",
                    "certainty in passing pair",
                    "certainty on call",
                    "certainty of caller result",
                    "repeated returns",
                    "different between runs",
                )
            },
        )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
