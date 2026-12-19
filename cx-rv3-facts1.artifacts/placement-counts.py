"""Count distinct status changes and placements by rule, per suite."""
from collections import defaultdict
from pathlib import Path
import os,sys
p=Path(os.environ["RUNDIR"])/"big"
tag=sys.argv[1]
suites="book","corpus","combos"
w=defaultdict(lambda:defaultdict(set))

def table(title):
    print("\n"+title+"\n\n| Rule | Book | Corpus | Combinations |\n|---|---:|---:|---:|")
    for key in sorted(w):
        print("|",key,"|"," | ".join(str(len(w[key][s])) for s in suites),"|")
    w.clear()

for line in (p/(tag+"-witness.tsv")).read_text().splitlines():
    s,n,q,i,k,start,reason,m,actual,why,carrier,source,targets,flags=line.split("\t")
    if "outer column" in flags:
        w["Closure field • "+reason][s].add((n,q,i))
    if "different row" in flags:
        if why=="instruction":
            why="span of grouped operation or desugared span"
        w[reason+" • "+why][s].add((n,q,i))
table("Retained rows with an alternate source location or a captured column")
for line in (p/(tag+"-diff.tsv")).read_text().splitlines():
    s,n,q,i,row,k,old,new,reason=line.split("\t")
    w[(old+" → "+new+" • "+reason).replace("['","").replace("']","")][s].add((n,q,i))
table("Status changes")
