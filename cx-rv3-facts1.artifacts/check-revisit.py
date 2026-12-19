"""Read all CP41 pointer targets in the body and near the source.
The sample packets may miss related facts on the normal successor."""
from observe_case import *
import csv,json
rev=Path(sys.argv[2]);tag=sys.argv[1]
for case in csv.reader(open(rev),delimiter='\t'):
 n,name,who,idx,line,kind,_,_,local,*rest=case
 if n not in sys.argv[3:]:continue
 root=base/tag;d=rb.Drawing(root,root/(name+'.z'))
 body=int(who);i=int(idx);line=int(line)
 t=list(pointer_targets(d))
 b=Body(d,d.bodies[body],t)
 print(n,name,'B',body,'row',i,'line',line,'body range',[v[2:4]for v in d.hir['body']if v[4]==b.owner])
 e=b.events[i]
 print(e)
 if e['k']=='LoanEnd':
    print('edge',b.blocks[e['at'][0]],'target',b.sites['bb%d[%d]'%tuple(e['successor'])])
 if n=='33-141':
    print([(k,q)for k,q in enumerate(b.events)if q["k"]=="Assignment"and (q["place"]["local"]==int(local)or q["at"]==e["at"])])
 direct={u.target:u for u in t if u.m.line==line}
 located={u.target:u for u in t if u.m.line in range(line-1,line+2)or u.m.binding and u.m.binding.body==body or
               any(a[2]<=u.m.line<=a[3]for a in d.hir['body']if a[4]==b.owner)}
 print('all marks on source row',[(j,m.id,bool(m.hit),m.words)for j,m in enumerate(d.marks)if m.line==line])
 print('pointer targets entire file',len(t),'in body, near or on binding',len(located),'source row',len(direct))
 for j,u in located.items():
    print(j,u.m.id,u.m.lane,u.m.line,u.m.words)
