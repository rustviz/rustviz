"""Audit changed-claims.py pairs across a product ordering change.
Offsets are used to read each actual quotation by the parent comparison.
Retain the exact quote, binding, mark, role, site and hit coordinate here.
The one allowed wording refinement adds the proven previous loop row.
"""
from collections import Counter
from pathlib import Path
import json,re,sys
stats=Counter()

def stable(claim):
    return {**claim,'cites':[{k:v for k,v in ref.items() if k not in ('explain','brief')}
                              for ref in claim["cites"]]}

def line(s):
    return re.sub(r"\bthe loop on L[1-9][0-9]* runs out of items\b","the loop runs out of items",s)

def compare(a,b):
    if a==b:return 'changed sentence position'
    if len(a["cites"])!=len(b["cites"]):return
    for l,r in zip(a['cites'],b['cites'],strict=True):
        if len(l['quotes'])!=len(r['quotes']):return
        for left,right in zip(l['quotes'],r['quotes'],strict=True):
            if left!=[line(q)for q in right]:return
    if {**b,"cites":[{**ref,"quotes":c["quotes"]}for ref,c in zip(b["cites"],a["cites"],strict=True)]}!=a:return
    return "previous loop named"

for row in map(json.loads,open(Path(sys.argv[1]))):
    if 'claim' in row:
        stats["same claim, context changed"]+=1
        continue
    before=stable(row["before"][0])
    match=[(label,r)for r in row["after"] if(label:=compare(before,stable(r[0])))]
    assert len(match)==1,(row["program"],row["body"],row["index"],before,row["after"])
    label,reading=match[0]
    stats[label]+=1
    if label=="previous loop named":
        print(json.dumps(row,ensure_ascii=False))
print(dict(stats),file=sys.stderr)
