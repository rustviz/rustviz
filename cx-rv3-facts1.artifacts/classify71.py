"""Classify the recorded changes to earlier event citations.
Preserve differences in marks, rows, wording, order and claim scope.
Never replace the literal comparison or award event credit here.
"""
import json,os,sys
from pathlib import Path
from collections import Counter
B=Path(os.environ["B"])
def code(ref):
    return {k:v for k,v in ref.items()if k not in ('brief','explain','quotes')}
def compare(a,z):
    if a["indices"]!=z["indices"]:return 'linked set'
    if a['reason']!=z['reason']:return 'recognition'
    if {k:v for k,v in a.items()if k!='cites'}!={k:v for k,v in z.items()if k!='cites'}:return 'attributes'
    left,right=a['cites'],z['cites']
    if len(left)!=len(right):return 'count'
    if list(map(code,left))!=list(map(code,right)):return 'mark or connection'
    if any(p['quotes']!=q['quotes']for p,q in zip(left,right)):return 'words'
    return 'offsets alone'
for stem in sys.argv[1:]:
    stats=Counter()
    touched=set()
    group=Counter()
    with open(B/(stem+'-receipts.jsonl'),'w')as out:
        for row in map(json.loads,open(B/(stem+'-claimdiff.jsonl'))):
            name,b,i=row['program'],row['body'],row['index']
            touched.add((name,b,i))
            if 'claim'in row:
                label='outside cited words'
                assert row['before']!=row['after']
                group[label]+=1
            else:
                a,ids,before=row['before']
                assert a['body']==b and i in a['indices'] and row['after']
                possible=[]
                for z,js,after in row['after']:
                    assert z['body']==b and i in z['indices']
                    assert all(q['hit']and q['at']and len(q['quotes'])==2 and all(q['quotes'])for q in a['cites']+z['cites'])
                    possible.append(compare(a,z))
                label=' or '.join(sorted(set(possible)))
                if len(possible)>1:label='alternatives '+label
                group[label]+=1
                if label!='offsets alone':
                    for z,_,_ in row['after']:stats[label,a['reason'],z['reason']]+=1
            print(json.dumps(dict(program=name,body=b,index=i,label=label)),file=out)
    selected=set()
    for l in open(B/(stem+'-recite.tsv')):
        f=l.rstrip().split('\t')
        selected.add((f[3],int(f[4]),int(f[5])))
    assert touched==selected
    print(stem,len(touched),sum(group.values()),dict(group))
    for k,v in stats.most_common():print(v,*k,sep='\t')
