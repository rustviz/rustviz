"""Retain the paired pointer evidence for the *original* S rows, CP23 to CP28.
Usage: python3 revisit-evidence.py "$B/revisit28.tsv" "$B/revisit28.jsonl" >"$A/cp28-revisit.tsv"
Run on those builds only. These are human assessments, not automatic credits.
"""
from collections import Counter,defaultdict
import csv
import json
from pathlib import Path
import sys

# Re-read each body and changed mark first. The numbers are sample ordinals.
fix={
 "005":"buffer takes the mutable reference, live until assert_eq! succeeds",
 "008":"next holds the mutable borrow of the chars iterator during the call",
 "019":"len takes an immutable reference to the temporary from args until return",
 "104":"success from the right operand moves to field two of the tuple supplied to drop",
 "109":"second field belongs to the first tuple element in the argument of extend",
 "112":"len borrows the fresh String until return",
 "173":"String::new supplies the first field of the tuple argument to Box::new",
 "179":"predicate names the L23 slice pattern, separately from the later comparison",
}
root=Path(__file__).resolve().parent
evidence=defaultdict(list)
with (root/"cp23-evidence.tsv").open() as f:
    for x in csv.DictReader(f,delimiter='\t'):
        if x["judgment"]=="S":
            evidence[x["draw"]].append(x)
cases={x["num"]:x for x in map(json.loads,Path(sys.argv[2]).read_text().splitlines())}
w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
w.writerow(["draw","assessment","automatic status","file","body","index","line",
            "question","answer","old hit","old mark","old Explain","old Brief",
            "new hit","new mark","x","y","new Explain","new Brief"])
counts=Counter()
with open(sys.argv[1]) as f:
    for x in csv.DictReader(f,delimiter='\t'):
        if x["old"]!="S":
            continue
        num=x["draw"]
        c=cases[num]
        before=evidence.pop(num)
        changed=False
        for old in before:
            m,=[m for m in c["marks"] if m["id"]==old["mark"]]
            changed|=m["words"]!=[old["Explain"],old["Brief"]]
            kind="addressed" if num in fix else "open"
            w.writerow([num,kind,x["automatic status"],*map(x.get,("file","body","index","line","question")),
                        fix.get(num,"original gap remains"),old["target"],old["mark"],old["Explain"],old["Brief"],
                        m["target"],m["id"],*m["hit"],*m["words"]])
        assert changed==(num in fix)
        counts[kind,x["automatic status"]]+=1
assert not evidence
print(dict(sorted(counts.items())), file=sys.stderr)
