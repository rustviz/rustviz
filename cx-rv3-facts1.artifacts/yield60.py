"""Intersect the coordinator's two preliminary yield maps with current
open *identities*. These are worker-supplied leads, never verdicts."""
from collections import Counter,defaultdict
from pathlib import Path
import csv,sys,gzip,os,re,json

R=Path(os.environ["RUNDIR"])
B=R/"big"
I=R/"inbox"
ledger=sys.argv[1]
name=B/ledger
groups=defaultdict(Counter)
links=defaultdict(list)
for kind in ["links-64","links2-6"]:
    with gzip.open(I/kind/"yield.tsv.gz","rt") as f:
        for q in csv.DictReader(f,delimiter="\t"):
            grp=q.get("bucket",q.get("group"))
            if not grp.startswith("b"):continue
            key=q["program"],q["body"],q.get("index",q.get("event"))
            links[key].append((grp,q["kind"],q.get("MIR",q.get("point")),q["source"],q.get("earlier_handoff") or ""))
handoff=defaultdict(list)
for d in range(1,77):
    f=I/("links-"+str(d))/"handoff.tsv"
    if f.exists():
        for row in csv.DictReader(f.open(),delimiter="\t"):
            if not row.get("program"):continue
            key=row["program"],row["body"],row["index"]
            handoff[key].append((d,row["reason"],row.get("priority")))
open={}
with gzip.open(str(name)+".open.gz","rt") as f:
    for line in f:
        fields=line.rstrip("\n").split("\t")
        key=tuple(fields[:3])
        assert key not in open
        open[key]=fields[3:]
writer=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
writer.writerow("group program body event kind mir source old_report priority reason local owner role line raw ty".split())
for key,items in sorted(links.items()):
    assert len(items)==1,key
    group,kind,point,source,cp=items[0]
    score=groups[group]
    score["before"]+=1
    if key not in open:continue
    now=open[key]
    score["remaining"]+=1
    if now[1]!=kind:
        score["kind mismatch"]+=1
        continue
    score["combos" if key[0].startswith("combos/") else "corpus"]+=1
    pri=reason=""
    for ix,w,p in handoff[key]:
        if str(ix)==cp or not cp:
            pri,reason=p,w
    if pri:score[pri]+=1
    writer.writerow([group,*key,kind,point,source,cp,pri,reason,now[0],*now[2:]])
for group,c in sorted(groups.items()):
    print(group,dict(c),file=sys.stderr)
