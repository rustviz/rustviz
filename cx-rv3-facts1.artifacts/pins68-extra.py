from read import *
import runpy
D=runpy.run_path(os.environ['A']+'/order67-mir.py')
for file,body,spots in [('for_tuple_pattern_borrow',3,{16,18,20}),('join_dot_fallback_1612',5,{3}),
                       ('rv3_issues/1847_join_copied_both_ways',3,{3}),('repoint_occurrences',4,{3,5}),
                       ('fork_release_marks_1884',6,{3,4}),('nrfix2_twophase_repoint',7,{18,19,20}),
                       ('borrow_end_nll',10,{2})]:
 b,f=D['fetch'](dict(file=file+'.rs',body=body),sys.argv[1])
 print(file,body,b['name'])
 for (a,z),line in f.code.items():
    if a in spots and not line.startswith(("Storage","Ascribe","FakeRead","PlaceMention","nop","ConstEvalCounter")):
        print('bb%d[%d]'%(a,z),line)
