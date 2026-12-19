"""Decide the unmatched retirements by independent NLL terminators.
Preserve the exact original witness, the source operation it names,
and the internal record on the final render. Never interpret an
internal proof as a reader credit.
"""
from pathlib import Path
import runpy,json,sys,re
from collections import Counter
from functools import lru_cache
from read import get
from nll65 import B
tag,dest=sys.argv[1:3]
M=runpy.run_path(str(Path(__file__).with_name('order67-mir.py')))
locate=M['D']['locate']
@lru_cache(maxsize=10)
def load(f):
    path=locate(f,tag)
    return get(path)['audit']
@lru_cache(maxsize=12)
def fresh(f,b):
    return M['fetch'](dict(file=f,body=b),tag)
def decide(r,q):
    f=r['file']
    audit=load(f)
    n=q['body']
    _,mir=fresh(f,n)
    points=[M['D']['bb'](pt) for pt in q['mir']]
    label=M['label']
    k=q['kind']
    result=dict(file=f,body=n,id=r['id'],kind=k,witness=q['witness'],words=[q['exp'],q['brief']],mir=q['mir'])
    # Evidence that each move is stated cannot substitute for the
    # whole-use restriction on a stroke after a partial move.
    assert k!='Access', (f, n, q['witness'], 'lost access statement')
    kind='End' if k=='Caption/Related' else k
    inner=[v for v in audit['internal'] if v['body']==n and v['witness']==q['witness'] and
                    v['fact']['kind']==kind]
    assert inner,(f,n,kind,q['witness'])
    result['internal']=inner
    if q['status']!='other':
        assert points[-1][0]in q['cleanup']
        result['cleanup']=points[-1][0]
        return result|dict(reason=q['status'])
    # Assertion-only successor. Check the comparison/panic in the target
    # itself or directly after dropping the same temporary as on success.
    b=points[-1][0]
    if k=='Drop':
        a,=points
        m=re.fullmatch(r'drop\((_\d+)\) -> \[return: bb(\d+), unwind: bb\d+\];',mir.code[a])
        assert m
        prev,=[(pt,s)for pt,s in mir.code.items()if s.startswith('switchInt') and
               re.search(r'\bbb'+str(b)+r'\b',s)]
        other,=[int(i)for i in re.findall(r'\bbb(\d+)',prev[1])if int(i)!=b]
        twin,=[(pt,s)for pt,s in mir.code.items() if pt[0]==other and s.startswith('drop('+m[1]+') -> ')]
        result['switch']=dict(point=label(prev[0]),statement=prev[1])
        result['other_drop']=dict(point=label(twin[0]),statement=twin[1])
        b=int(m[2])
    else:
        x,y=points
        assert y[1]==0 and mir.code[x].startswith('switchInt(')
        assert re.search(r'\bbb'+str(y[0])+r'\b',mir.code[x])
    end=max(pt for pt in mir.code if pt[0]==b)
    text=mir.code[end]
    assert ('panic' in text or 'assert_failed' in text)and 'return:'not in text,(f,text)
    result['reporter']=dict(point=label(end),statement=text)
    return result|dict(reason='assertion failure after matching drop'if k=='Drop'else 'assertion failure edge')

if __name__=='__main__':
    stats=Counter()
    count=0
    with (B/(dest+'-retired.jsonl')).open('w')as out:
        for r in map(json.loads,open(B/(dest+'-review-mir.jsonl'))):
            if r['status']!='no match at witness':continue
            count+=1
            for q in r['claims']:
                if q['new']:continue
                row=decide(r,q)
                stats[row['reason'],q['kind']]+=1
                print(json.dumps(row,ensure_ascii=False,separators=(',',':')),file=out)
    print(count,'marks',sum(stats.values()),'unmatched proofs')
    for k,v in sorted(stats.items()):print(v,*k)
