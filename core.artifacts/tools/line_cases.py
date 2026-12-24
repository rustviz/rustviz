"""One entry per unanswered assertion on an exact binding, before repairs."""
from pathlib import Path
import sys,collections,json
root,out=map(Path,sys.argv[1:3])
seen=[]
counts=collections.Counter()
programs=collections.defaultdict(set)
for line in open(root/'exact.jsonl'):
    z=json.loads(line)
    k,w,p,r,v,op,code,t,f,decl,ab,n,e,ours,asked,prior,nexts,m,flags,fields,diag=z
    if k=='state' or w in ('different body','different declaration','no HIR column','unresolved name','probe failed'):continue
    assert asked==ours and asked is not None
    b=next(b for b in json.load(open(root/'tables'/(p+'.json')))['bodies'] if b['name']==f)
    insertion=b['insertions'].get(str(r))
    where=b['instructions'][n][:3]
    if w=='word disagrees with chosen instruction' and t=='Borrowed' and op=='assign':
        why='loan named the binding in place of the referent'
    elif insertion is None:
        why='no entry for next statement' if not any(a[2]=='Assign' for a in nexts) else 'no exit at end of block'
    elif where[1] is None:why='silent instruction before join'
    else:why='exit follows different arm'
    counts[why]+=1
    programs[why].add(p)
    seen.append(dict(program=p,body=f,binding=ours,variable=v,row=r,operation=op,answer=code,
                     result=k,cause=why,claim=t,stretch=ab,chosen=where,boundary=insertion,marker_after=nexts))
out.write_text(json.dumps(seen,indent=2,ensure_ascii=False)+'\n')
print(root.name,len(seen),'matched conflicts,',len(counts),'causes (cases/programs)',', '.join(f'{k} {n}/{len(programs[k])}' for k,n in counts.items()))
