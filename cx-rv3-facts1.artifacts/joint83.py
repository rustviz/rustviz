"""Resolve each new citation on the actual CP70 diagrams. Preserve the
worker's raw comparison, independently test for moved sentence spans,
and flag *all* discrepancies for review. No change to the score.
"""
import os,sys,csv,json,gzip,copy
from pathlib import Path
from collections import Counter
from links.evidence import citations,records

B=Path(os.environ['B'])
I=Path(os.environ.get('I',B.parent/'inbox'))
old,new=sys.argv[1:3]
out=lambda s:B/(new+s)
def key(d):
    e=d['event']
    return d['program'],e['body'],e['index']
def table(p):
    f=gzip.open(p,'rt') if p.suffix=='.gz' else p.open()
    with f:
        d={}
        for r in csv.reader(f,delimiter='\t'):
            assert r[1:3]==['missing','stated']
            k=r[3],int(r[4]),int(r[5])
            assert k not in d
            d[k]=r
    return d
def receipts(path):
    with gzip.open(path) as f:
        d={}
        for obj in map(json.loads,f):
            k=key(obj)
            assert k not in d and obj['before']=='missing' and obj['event']['result']=='stated'
            links=obj['event'].pop('links')
            assert len(set(links))==len(links)==len(obj['claims']) and links
            d[k]=obj
    return d
def where(a,b):
    if a==b:return 'identical'
    a=copy.deepcopy(a)
    if len(a)!=len(b):return 'claim count'
    for x,y in zip(a,b):
        if len(x['cites'])!=len(y['cites']):return 'mark count'
        for c,d in zip(x['cites'],y['cites']):
            for field in ('explain','brief'):
                if c[field]!=d[field]:
                    if c[field][1]!=d[field][1]:return 'clause width'
                    c[field][0]=d[field][0]
    if a==b:return 'same quote moved'
    for x,y in zip(a,b):
        for c,d in zip(x['cites'],y['cites']):
            c['quotes']=d['quotes']
    return 'changed words' if a==b else 'other change'

def run():
    selected=table(out('-keys.tsv'))
    previous=0
    seen=set()
    prior=Counter()
    with (out('-check-replays.tsv')).open('w') as keys, gzip.open(out('-evidence.jsonl.gz'),'wt') as gains, gzip.open(out('-check-changes.jsonl.gz'),'wt') as changes:
        for left,right in zip(records(old),records(new),strict=True):
            name=left['program']
            assert right['program']==name and left['compiler']==right['compiler']
            for e,v in zip(left['events'],right['events'],strict=True):
                k=name,v['body'],v['index']
                assert {j:l for j,l in e.items() if j not in ('result','links')}=={j:l for j,l in v.items() if j not in ('result','links')}
                update=k in selected
                claims=list(citations(right,v)) if e['links'] or update else None
                if e['links']:
                    previous+=1
                    assert e['result']==v['result']=='stated'
                    before=list(citations(left,e))
                    verdict=where(before,claims)
                    prior[verdict]+=1
                    same=verdict=='identical'
                    if not same or any(left['targets'][str(c['target'])]!=right['targets'][str(c['target'])] for x in before for c in x['cites']):
                        if same:prior['changed context']+=1
                        print(json.dumps(dict(key=k,before=before,after=claims,change=verdict),ensure_ascii=False),file=changes)
                        print('prior','stated','stated',*k,v['k'],v['line'],verdict,file=keys,sep='\t')
                if not update:
                    assert e['result']==v['result']
                    continue
                assert e['result']=='missing' and v['result']=='stated' and not e['links'] and claims
                assert k not in seen
                seen.add(k)
                r=selected[k]
                print(*r,sep='\t',file=keys)
                print(json.dumps(dict(suite=r[0],program=name,compiler=right['compiler'],event=v,before='missing',claims=claims),ensure_ascii=False,separators=(',',':')),file=gains)
    print('prior',previous,dict(prior),'added',len(seen))
    assert seen==selected.keys()

def compare():
    local=receipts(out('-evidence.jsonl.gz'))
    rows=table(out('-keys.tsv'))
    assert local.keys()==rows.keys()
    relay={}
    rr={}
    origin={}
    def add(prefix,td,src,replace=False):
        old=receipts(td)
        listed=table(src)
        assert old.keys()==listed.keys()
        common=relay.keys()&old.keys()
        assert not common or replace and all(origin[k]=='links-149' for k in common)
        print(prefix,len(old),'superseded',len(common))
        for k,x in old.items():
            if k in common:
                assert relay[k]['event']==x['event'] and relay[k]['compiler']==x['compiler']
            relay[k]=x
            origin[k]=prefix
            rr[k]=listed[k]
    for p in (B/'batch83.txt').read_text().splitlines():
        add(p,I/p/'evidence.jsonl.gz',I/p/'keys.tsv.gz')
    p=I/'89-astra-proposal45'
    add('p45c',p/'p45c-evidence.jsonl.gz',p/'p45c-keys.tsv',True)
    counts=Counter()
    with (out('-relay-change.jsonl')).open('w')as diff:
        for k in sorted(relay.keys()|local.keys()):
            a=relay.get(k)
            b=local.get(k)
            if a and b:
                assert a['compiler']==b['compiler'] and a['event']==b['event'] and a['suite']==b['suite']
                label=where(a['claims'],b['claims'])
                if rr[k]!=rows[k]:label+='; key reason changed'
            else:label='unconfirmed' if a else 'extra'
            counts[label]+=1
            if label!='identical':
                print(json.dumps(dict(key=k,origin=origin.get(k),worker=a,local=b,change=label),ensure_ascii=False),file=diff)
    print('after overlap',len(relay),'local',len(local),dict(counts))
    assert not counts['unconfirmed']

if sys.argv[3:]!=['--compare']:run()
compare()
