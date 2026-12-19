import runpy,sys
from read import *
D=runpy.run_path(os.environ['A']+'/order67-mir.py')
for fn,bdy,rows in [('or_pattern_join_review',3,(1,4,5,6,9,10)),('or_pattern_join_review',5,(0,4,5,6,9,10)),('or_pattern_join_review',7,(8,12,13,14)),('same_name_bindings_1400',4,(11,19)),('cond_holder_local_ref_1475',3,(35,)),('fork_release_marks_1884',6,(3,4)),('or_pattern_arms',3,(23,24,25)),('edition2024/or_pattern_if_let_chain_ref_different_places',3,(10,11,12,13))]:
 a={'file':fn+'.rs','body':bdy}
 try:b,f=D['fetch'](a,"v67b")
 except Exception as e:print(a,str(e));continue
 print(fn,b['name'])
 for (k,j),s in f.code.items():
  if k in rows and not any(p in s for p in ['Storage','Ascribe','FakeRead','PlaceMention','nop','ConstEvalCounter','falseEdge','goto ->']):
   print(f"bb{k}[{j}]",s)
