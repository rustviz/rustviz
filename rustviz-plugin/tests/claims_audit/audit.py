"""audit.py WORK OUTPUT. WORK contains base, new, refc, ref and off from render.py."""
from collections import Counter, defaultdict
import gzip
import html
import json
from pathlib import Path
import random
import re
import sys
import zlib

classes = "contradicted model_maybe unverified empty_domain unresolved_mark unassessed supported discordant".split()
work, out = map(Path, sys.argv[1:])
out.mkdir(parents=True, exist_ok=True)
files = sorted(p.relative_to(work / "base") for p in (work / "base").rglob("*.z"))
assert set(files) == {p.relative_to("rustviz-plugin/tests").with_suffix(".z")
                      for pattern in ("*.rs", "*/*.rs") for p in Path("rustviz-plugin/tests").glob(pattern)}


def load(folder, name):
    return json.loads(zlib.decompress((work / folder / name).read_bytes()))


def visible(svg):
    for text in re.findall(r'data-tooltip-text="([^"]*)"', svg):
        yield html.unescape(re.sub(r'</?span(?: [^>]*)?>|<br\s*/?>', '', html.unescape(text)))


def collect(folder):
    keys = [defaultdict(set), defaultdict(set)]
    examples = {}
    checks = Counter()
    with gzip.open(out / (folder + ".jsonl.gz"), "wt", compresslevel=3) as ledger:
        for path in files:
            name = str(path.with_suffix(".rs"))
            rv = load(folder, path)
            if "error" in rv:
                print(folder, name, rv["error"])
                continue
            checks["programs"] += 1
            sc = rv["facts"]["text_claims"]
            assert not sc["errors"], name
            titles = {p: list(visible(rv[p + "_panel"])) for p in ("timeline", "code")}
            for r in sc["records"]:
                if not r["claims"]:
                    continue
                title = titles[r["panel"]][r["ordinal"]]
                if r["range"] is not None:
                    a, b = r["range"]
                    assert title.encode()[a:b].decode() == r["text"], (name, title, r)
                    checks["ranged"] += 1
                else:
                    checks["unranged"] += 1
                    if folder == "new":
                        assert all(c["audit"] == "unassessed" for c in r["claims"])
                print(json.dumps([name, title, r], separators=(",", ":")), file=ledger)
                for c in r["claims"]:
                    template, verdict = c["template"], c["audit"]
                    checks["entries"] += 1
                    checks["meter_exhausted"] += c["exhausted"]
                    marks = tuple(sorted(c["marks"])) or (r["target"],)
                    logical = (template, name, c["body"], marks)
                    physical = (template, name, r["panel"], r["ordinal"], r["clause"])
                    keys[0][logical].add(verdict)
                    keys[1][physical].add(verdict)
                    if verdict == "contradicted":
                        examples.setdefault(logical, (name, r["ordinal"], title, c))
    print(folder, checks)
    return [{k: next(iter(v)) if len(v) == 1 else "discordant" for k, v in group.items()}
            for group in keys], examples


def table(old, new, label):
    print("\n###", label, "\n")
    print("|Template|Total|" + "|".join(classes) + "|")
    print("|---|" + "---:|" * (len(classes) + 1))
    for template in sorted({k[0] for k in old.keys() | new.keys()}) + ["Total"]:
        a, b = [Counter(v for k, v in group.items() if template in ("Total", k[0])) for group in (old, new)]
        print(f"|{template}|{sum(a.values())} → {sum(b.values())}|" +
              "|".join(f"{a[c]} → {b[c]}" for c in classes) + "|")
    for family in ["owns", "init.staged"]:
        transitions = Counter((old.get(k), new.get(k)) for k in old.keys() | new.keys() if k[0] == family)
        print(label, family, "changed", sum(n for (a, b), n in transitions.items() if a != b), "of", sum(transitions.values()))
        (out / (label + "-" + family + ".tsv")).write_text("".join(
            f"{a}\t{b}\t{n}\n" for (a, b), n in sorted(transitions.items(), key=str)))


old, baseline = collect("base")
new, examples = collect("new")
for a, b, label in zip(old, new, ["Logical", "Physical"]):
    table(a, b, label)
remaining = sorted(k for k, v in new[0].items() if v == "contradicted")
owners = [k for k in remaining if k[0] == "owns"]
last = [k for k in remaining if k[0].startswith("last_use.")]
sample = random.Random(72049).sample(owners, min(30, len(owners))) + last
print("sample", len(sample), "of", len(owners), "owns and", len(last), "last use")
(out / "sample.json").write_text(json.dumps([examples[k] for k in sample], indent=1))
for key in sample:
    name, i, title, c = examples[key]
    print(name, i, c["function"], c["subject"]["binding"], title, c["witness"][:115])

# Supply a stable supplementary review cohort if the remaining population
# is smaller than the requested 30. Keep its denominator separate.
prior = sorted(k for k, v in old[0].items() if k[0] == "owns" and v == "contradicted")
extra = random.Random(72049).sample(prior, min(30, len(prior)))
(out / "prior.json").write_text(json.dumps([baseline[k] for k in extra], indent=1))
print("B1 supplement", len(extra), "of", len(prior))
for k in extra:
    n, i, title, c = baseline[k]
    print(n, i, c["function"], c["subject"]["binding"], new[0].get(k), title, c["witness"][:100])
