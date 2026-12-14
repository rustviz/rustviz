"""fresh.py OUTPUT. Draw a separate review sample from changed, ranged verdicts."""
import gzip
import json
from pathlib import Path
import random
import sys

out = Path(sys.argv[1])


def entries(which):
    with gzip.open(out / (which + ".jsonl.gz"), "rt") as ledger:
        for line in ledger:
            name, title, r = json.loads(line)
            for c in r["claims"]:
                k = (name, r["panel"], r["ordinal"], r["clause"], c["template"])
                yield k, (name, r["ordinal"], title, c)


old = {k: item[3]["audit"] for k, item in entries("base")}
choices = {"owns": [], "last_use.path": []}
for k, item in entries("new"):
    if k[-1] in choices and old.get(k) == "contradicted" and item[3]["audit"] == "supported":
        choices[k[-1]].append(item)
rng = random.Random(341906)
selected = []
for k, values in choices.items():
    batch = rng.sample(values, min(4, len(values)))
    print(k, len(batch), "of", len(values))
    selected.extend(batch)
(out / "fresh.json").write_text(json.dumps(selected, indent=1))
for name, i, title, c in selected:
    print(name, i, c["function"], c["subject"]["binding"], title, c["witness"])
