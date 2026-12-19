"""Partition a product change, separating a permutation from a new proof.
Run changed-claims.py first. Preserve both operands from every changed
citation separately from the assertions on stable reader-only batches.
"""
from pathlib import Path
import collections
import csv
import gzip
import json
import os
import sys
from links.evidence import records, citations

root = Path(os.environ["RUNDIR"])/"big"
before, after, marks = sys.argv[1:]
keys = collections.defaultdict(set)
changes = set()
stats = collections.Counter()
swapped = collections.Counter()

def suite(name):
    return name.partition("/")[0] if name.startswith(("book/","combos/")) else "corpus"

def without(c):
    return {k:v for k,v in c.items() if k != "cites"}

def anchors(c,quotes):
    omit = {"explain","brief"}
    if not quotes:
        omit.add("quotes")
    return [{k:v for k,v in a.items() if k not in omit} for a in c["cites"]]

with (root/marks).open() as f:
    for r in csv.DictReader(f,delimiter="\t"):
        if r["suite"] in ("book","corpus","combos"):
            assert r["change"] in ("permutation","words")
            assert r["old_hit"]==r["hit"]
            changes.add((r["program"],r["mark"]))
with (root/(after+"-claimdiff.jsonl")).open() as f:
    for line in f:
        r=json.loads(line)
        name=r["program"]
        key=name,r["body"],r["index"]
        if "claim" in r:
            old=r["claim"]
            kind="surrounding"
        else:
            old=r["before"][0]
            assert r["after"],key
            choices=[x for x,ids,text in r["after"]]
            exact=[x for x in choices if without(x)==without(old)]
            same=[x for x in exact if anchors(x,False)==anchors(old,False)]
            if same:
                kind=("position only" if any(anchors(x,True)==anchors(old,True) for x in same)
                      else "new quote")
            elif exact:
                kind="different carrier"
            else:
                other=tuple(sorted({x["reason"] for x in choices}))
                kind="different premise"
                swapped[old["reason"],other]+=1
        if kind in ("surrounding","position only","new quote"):
            assert any((name,c["id"]) in changes for c in old["cites"]), (key,kind)
        keys[key].add(kind)
        stats[kind]+=1
print("previously cited",len(keys),"in",len({k[0] for k in keys}),"links",dict(stats))
for (a,b),n in swapped.most_common():
    print(n,a,"=>",b)
edits = {}
for l in (root/(after+"-keys.tsv")).read_text().splitlines():
    s,orig,new,name,b,n,*_=l.split("\t")
    assert suite(name)==s and (orig,new)==("missing","stated")
    key=name,int(b),int(n)
    assert key not in keys and key not in edits
    edits[key]=l
print("newly cited",len(edits),"in",len({k[0] for k in edits}))
seen=set()
programs=events=0
with gzip.open(root/(after+"-transition.jsonl.gz"),"wt") as quotes, (root/(after+"-transition.tsv")).open("w") as sel:
    for a,b in zip(records(before),records(after),strict=True):
        name=b["program"]
        assert name==a["program"] and a["compiler"]==b["compiler"]
        programs+=1
        for old,row in zip(a["events"],b["events"],strict=True):
            events+=1
            key=name,row["body"],row["index"]
            if old["result"]!=row["result"]:
                assert key in edits and (old["result"],row["result"])==("missing","stated")
            if key not in keys and key not in edits:
                continue
            assert key not in seen and row["links"] and row["result"]=="stated"
            seen.add(key)
            print(suite(name),old["result"],row["result"],*key,row["k"],row["line"],
                  ", ".join(sorted(keys.get(key,["additional"]))),sep="\t",file=sel)
            print(json.dumps(dict(program=name,compiler=b["compiler"],event=row,before=list(citations(a,old)),after=list(citations(b,row))),
                  ensure_ascii=False,separators=(",",":")),file=quotes)
assert seen==set(keys)|set(edits)
print("checked",programs,events,"for replay",len(seen),"in",len({k[0] for k in seen}))
