"""Attach an explanation to each changed CP52 hover in both styles."""
import csv, re, sys, os
from pathlib import Path
from collections import Counter, defaultdict


root = Path(os.environ["RUNDIR"])/"big"
by_program = defaultdict(set)
variants = Counter()
changed = defaultdict(dict)
with (root/"panel52.tsv").open() as data:
    for row in csv.DictReader(data, delimiter="\t"):
        loc = row["suite"], row["file"], row["element"], row["mark"]
        assert row["style"] not in changed[loc]
        assert row["old"] and row["new"] and row["new"] != row["old"]
        changed[loc][row["style"]] = row
for loc, rows in changed.items():
    assert set(rows) == {"explain","brief"}
    old = rows["explain"]["old"]
    new = rows["explain"]["new"]
    why = set()
    if re.search(r"(?:move|copy) from the captured \S+ to (?!the return value)",new):
        why.add("Identify the argument consuming the captured value")
    if "nothing is left to drop from" in new:
        assert "no destructor runs for" in old
        why.add("The invocation ends with its sole owned field moved out")
    if re.search(r"(?:when the captured \w+ is (?:true|false)|in the (?:else|then) branch)",new,re.I):
        why.add("The Boolean copied from the closure selects the edge")
    if re.search(r"the captured \**\w+[₀-₉]",new):
        why.add("Use the shadow number of the original binding")
    if rows["explain"]["reason"] == "caption":
        assert new=="String::from" and "Ok payload" in old
        why.add("The qualified arrow supplies the payload receipt and the glyph names the call")
    if rows["explain"]["reason"] == "missing record":
        assert ":call:" in loc[-1]
        why.add("The adjacent dot lends both strings to this coincident call glyph")
    assert why,loc
    by_program[loc[:2]].update(why)
    variants.update(why)
out = csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
out.writerow(["suite","file","reason"])
for key, reasons in sorted(by_program.items()):
    out.writerow([*key,". ".join(sorted(reasons))+"."])
print(len(changed),len(by_program),Counter(k[0] for k in by_program),variants,file=sys.stderr)
