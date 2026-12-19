"""Audit the CP65 reader-only change, including the 12 declared withdrawals.

This supplements the positive-only check. It is limited to the named CP64
and CP65 ledgers. Never give credit here or rewrite a worker's evidence.
Check all signed key lines, immutable inventory rows, and all inherited
citations. On the exact CP64 comparison also compare each new receipt with
the owner's export, apart from aggregate claim offsets.
"""
from collections import Counter
from links.evidence import root,records,citations
from pathlib import Path
import sys,os,json,gzip,re

before,after=sys.argv[1:3]
workers=[Path(d)for d in sys.argv[3:]]
assert (before,after)in {("b79h","b80c"),("b80b","b80j")}
cfg=after=="b80c"
def lines(f):
    with gzip.open(f,'rt')as src:return list(src)
def identity(row):
    return row["program"],row["event"]["body"],row["event"]["index"]
def strip(ev):
    return {k:v for k,v in ev.items()if k not in ("links","result")}
def claims(row):
    e=row["event"]
    links=e["links"]
    assert len(row["claims"])==len(set(links))==len(links)>0
    assert all(re.fullmatch("b"+str(e["body"])+r"/\d+",k) for k in links)
    assert e["result"]=="stated" and row["before"]=="missing"
    return {**row,"event":{k:v for k,v in e.items() if k!="links"}}

keys=Counter()
withdrawn={}
added={}
for worker in workers:
    new=list(map(json.loads,lines(worker/"evidence.jsonl.gz")))
    lost=[]
    if worker.name=="links2-42":
        lost=list(map(json.loads,lines(worker/"withdrawals.jsonl.gz")))
    log=lines(worker/"keys.tsv.gz")
    assert len(log)==len(new)+len(lost)
    keys.update(log)
    for q in new:
        k=identity(q)
        assert k not in added and k not in withdrawn,k
        added[k]=claims(q)
    for q in lost:
        k=identity(q)
        assert k not in added and k not in withdrawn,k
        assert q["suite"]=="corpus" and q["before"]=="stated" and q["event"]["result"]=="missing"
        assert q["withdrawal"] and len(q["claims"])==1
        withdrawn[k]=q
assert len(withdrawn)==12 and len({x[0] for x in withdrawn})==7
observed=Counter((root/(after+"-keys.tsv")).read_text().splitlines(keepends=True))
print("Expected",len(added),"gains",len(withdrawn),"withdrawals",len(keys),"rows")
print("Signed rows unobserved",sum((keys-observed).values()),"additional",sum((observed-keys).values()))
for name,items in (("absent",keys-observed),("extra",observed-keys)):
    for line in items:print(name,line,end='')
print("Begin frozen comparison",flush=True)
old=Counter()
increases=Counter()
reductions=Counter()
counts=Counter()
mismatch=[]
with gzip.open(root/(after+"-signed-evidence.jsonl.gz"),"wt")as log:
    for a,b in zip(records(before),records(after),strict=True):
        program=a["program"]
        suite=program.split("/")[0] if program.startswith(("book/","combos/"))else "corpus"
        assert a["program"]==b["program"] and a["schema"]==b["schema"]==2
        assert a["compiler"]==b["compiler"]
        counts["files"]+=1
        for l,r in zip(a["events"],b["events"],strict=True):
            counts["events"]+=1
            assert strip(l)==strip(r)
            key=(program,l["body"],l["index"])
            if key in withdrawn:
                expected=withdrawn.pop(key)
                assert l["result"]=="stated"and r==expected["event"] and not r["links"]
                assert expected["compiler"]==a["compiler"] and strip(l)==strip(expected["previous"])
                prior=list(citations(a,l))
                assert prior==expected["claims"],(key,prior,expected["claims"])
                targets={}
                for c in prior:
                    for ref in c["cites"]:
                        i=str(ref["target"])
                        targets[i]=a["targets"][i]
                        if i in b["targets"]:assert targets[i]==b["targets"][i]
                assert targets==expected["targets"],(key,targets,expected["targets"])
                row=dict(**expected)
                row["previous"]=l
                reductions[suite,r["k"]]+=1
            elif l["links"]:
                assert r["result"]==l["result"]=="stated"
                left=[a["claims"][k]for k in l["links"]]
                right=[b["claims"][k]for k in r["links"]]
                assert left==right,(key,left,right)
                old["keys"]+=1
                old["links"]+=len(left)
                for c in left:
                    for t in c["cites"]:
                        i=str(t["target"])
                        assert a["targets"][i]==b["targets"][i]
                continue
            elif r["result"]==l["result"]:
                assert not r["links"]
                continue
            else:
                assert l["result"]=="missing"and r["result"]=="stated"
                assert key in added,key
                expected=added.pop(key)
                row=dict(suite=suite,program=program,compiler=a["compiler"],event=r,
                         before="missing",claims=list(citations(b,r)))
                if claims(row)!=expected:
                    mismatch.append(key)
                increases[suite]+=1
            print(json.dumps(row,ensure_ascii=False),file=log)
print("Inventory",dict(counts),"retained",dict(old),"additions",dict(increases),"withdrawals",dict(reductions))
print("New receipts differing from worker CP64 version",len(mismatch),mismatch[:8])
assert observed==keys and not withdrawn and not added
if cfg:assert not mismatch
