from observe_case import *
from rv3_bound_dots import rows
from rv3_contact import column,on_site
from rv3_inventory import loc
import csv
seen=set()
for u in csv.reader(open(base/"b83t-keys.tsv"),delimiter='\t'):
 if u[1]!='stated':continue
 name,owner,i=u[3:6]
 if (name,owner) in seen:continue
 seen.add((name,owner))
 root=base/'v67b';d=rb.Drawing(root,root/(name+".z"))
 b=Body(d,d.bodies[int(owner)],list(pointer_targets(d)))
 e=b.events[int(i)];l=e["place"]["local"]
 print(name,"b",owner,"l",l,e['k'])
 print("alias",b.v[l].get('names'))
 label=b.root(l);print("name",label)
 if not label:continue
 print('events',[(j,x['k'],x["at"],b.site(j)['span']) for j,x in enumerate(b.events)if x['place']['local']==l][:14])
 print("handles",[(h,d.chosen.get(h),[(k.body,k.local,k.line)for k in d.declared[h]],sorted(d.tokens[h]))for h,c in d.columns.items()if c==label])
 print("declared",d.bindings[label])
 for t in b.target:
    if t.m.column!=label or t.m.role not in ('dot','call'):continue
    print(t.target,t.m.line,t.m.role,t.m.lane,t.m.handle,t.m.binding and t.m.binding.local,"hdr",t.m.handle in d.chosen,"dot",t.m.id in d.dot_definitions,"loop",d.loop_declarations.get((t.m.handle,t.m.line)),"bounds",rows(d).get((t.m.handle,t.m.line)),t.m.words[1][:54])
