"""Reconcile the relay union on distinct products.
First require exact equality to all relays on the worker product.
Then re-open overlapping claims on the current product. Earlier
replaced gains cannot count again. Keep old and new citations for
inspection, including the additional binding cases.
"""
import os,sys,json,gzip
from collections import Counter
from pathlib import Path
from links.evidence import records,citations
root=Path(os.environ['B'])
def gains(prefix):
    result={}
    with gzip.open(root/(prefix+'-evidence.jsonl.gz'))as stream:
        for line in stream:
            obj=json.loads(line)
            e=obj['event']
            key=obj['program'],e['body'],e['index']
            assert key not in result and e['result']=='stated' and obj['before']=='missing'
            assert len(set(e.pop('links')))==len(obj['claims']) and obj['claims']
            result[key]=obj
    return result
def keys(prefix):
    result=set()
    for line in open(root/(prefix+'-keys.tsv')):
        suite,prev,now,file,b,i,*_=line.rstrip().split('\t')
        key=file,int(b),int(i)
        assert (prev,now)==('missing','stated') and key not in result
        result.add(key)
    return result
a,b,c,d=sys.argv[1:5]
start=keys(a)
old=gains(b)
first=keys(c)
second=gains(d)
assert set(old)==keys(b)
assert set(second)==keys(d)
assert start.issubset(first)
assert set(first).isdisjoint(second)
assert set(old).issubset(first|second.keys())
common=second.keys()&old.keys()
assert common
for k in common:assert second[k]==old[k],k
earlier=old.keys()&first
extra=second.keys()-old.keys()
print("relay",len(old),"identical",len(common),"already credited",len(earlier),"additional",len(extra))
print("initial",len(start),"prior",len(first),"now",len(second),"cumulative",len(first)+len(second))
paired={}
lookup=earlier|extra
for doc in records(d):
    f=doc['program']
    for ev in doc['events']:
        k=f,ev['body'],ev['index']
        if k not in lookup:continue
        assert ev['result']=='stated'
        other=old[k]if k in earlier else second[k]
        assert doc['compiler']==other['compiler']
        assert {i:j for i,j in ev.items()if i!='links'}==other['event']
        new=list(citations(doc,ev))
        assert new
        if k in extra:
            assert second[k]['claims']==new
            assert {a['reason']for a in new}=={'mutable reference moved from Some into its binding'}
        paired[k]=dict(file=f,body=k[1],index=k[2],event=ev,
                        category='earlier'if k in earlier else 'additional',
                        before=other['claims']if k in earlier else [],after=new)
assert paired.keys()==earlier|extra
stats=Counter()
with open(root/(d+'-overlap.jsonl'),'w') as out:
    for k,x in sorted(paired.items()):
        stats[x['category'],x['event']['k'],tuple(a['reason']for a in x['after'])]+=1
        print(json.dumps(x,ensure_ascii=False,separators=(',',':')),file=out)
for k,n in sorted(stats.items()):print(n,*k)
