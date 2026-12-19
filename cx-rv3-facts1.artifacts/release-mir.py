"""Locate changed and retired readings in fresh rustc NLL dumps.

Use compiler export to select a function only. Save the actual instructions,
source and debug locals. For removed readings distinguish a statement in
a cleanup block and an unwind edge into one from a normal path.
"""
from collections import Counter
from functools import lru_cache
import json,sys,re,os,runpy
from pathlib import Path
from nll65 import B,source
M=runpy.run_path(str(Path(__file__).with_name('order67-mir.py')))
tag,dest=sys.argv[1:3]

@lru_cache(maxsize=24)
def read(name,body):
    b,f=M['fetch'](dict(file=name,body=body),tag)
    cleanup={int(i) for i in re.findall(r'^    bb(\d+) \(cleanup\): \{$',f.text,re.M)}
    return b['name'],f,cleanup

def locate(name,record):
    body,witness,kind,arm,lead,exp,brief,_=record
    func,f,cleanup=read(name,body)
    refs=[M['D']['bb'](q)for q in re.findall(r'bb\d+\[\d+\]',witness)]
    heads=dict(body=body,func=func,witness=witness,kind=kind,exp=exp,brief=brief,arm=arm)
    status='other'
    if witness.startswith('Edge('):
        a,b=refs
        if a[0]in cleanup:status='cleanup block'
        elif b[0]in cleanup:
            if re.search(r'\bunwind: bb'+str(b[0])+r'\b',f.code[a]):
                status='unwind edge'
            else:
                # No normal destination for a diverging call. rustc
                # prints the single successor without an edge label.
                assert f.code[a].endswith(f' -> bb{b[0]};'),(name,witness,f.code[a])
                status='only edge to cleanup'
    elif witness.startswith('Point('):
        a,=refs
        if a[0]in cleanup:status='cleanup block'
    heads.update(status=status,mir={M['label'](a):f.code[a] for a in refs},
                 cleanup=sorted(cleanup))
    return heads

def sample(task):
    name=task['file']
    r=task['item']
    a=r['after']
    lines=source(name).read_text().splitlines()
    src=[]
    if m:=re.search(r'@L(\d+)(?:-(\d+))?:',r['mark']):
        i,j=int(m[1]),int(m[2]or m[1])
        src=[(l+1,lines[l])for l in range(max(0,i-4),min(len(lines),j+2))]
    body={}
    for k in sorted({q[0] for q in a['proof']}):
        func,f,cleanup=read(name,k)
        body[k]=dict(name=func,debug=[q.strip().split('//')[0].strip()for q in f.text.splitlines()
                                       if re.match(r'^\s*debug ',q)],
                     code={M['label'](pt):text for pt,text in f.code.items()},cleanup=sorted(cleanup))
    return dict(file=name,target=task['target'],mark=r['mark'],words=a['read']['words'],
                source=src,proof=[locate(name,q) for q in a['proof']],body=body)

def loss(task):
    name=task['program']
    results=[]
    for part in task['claims']:
        if part['quotes']:continue
        rec=locate(name,part['before'])
        rec['new']=[dict(id=k[0],kind=q[2],brief=q[6],exp=q[5],targets=tg)
                    for k,q,tg in part['candidates']]
        results.append(rec)
    return dict(file=name,mark=task['id'],status=task['status'],visible=task['visible'],
                claims=results,old=task['old']['words'])

for method,fn in [('sample',sample),('review',loss)]:
    stats=Counter()
    with open(B/(dest+'-'+method+'-mir.jsonl'),'w')as output:
        for n,row in enumerate(map(json.loads,open(B/(dest+'-'+method+'.jsonl'))),1):
            result=fn(row)
            result['id']=n
            print(json.dumps(result,ensure_ascii=False,separators=(',',':')),file=output)
            if method=='review':
                key=('hidden'if not result['visible']else 'visible',result['status'])
                stats[key+('marks',)]+=1
                for claim in result['claims']:stats[key+(claim['status'],claim['kind'])]+=1
    print(method,n,'readings')
    for k,v in sorted(stats.items()):print(v,*k)
