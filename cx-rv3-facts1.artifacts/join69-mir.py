from read import *
import runpy
D=runpy.run_path(os.environ["A"]+"/order67-mir.py")
for file,body,spots in [('assign_branch_keeps_ref_1430',3,[*range(19,28),*range(33,38)]),
                       ('rv3_reference_lender_titles',6,range(3,8))]:
 r,f=D['fetch'](dict(file=file+'.rs',body=body),sys.argv[1])
 for a in spots:
    seq=[(j,s)for (k,j),s in f.code.items() if k==a and not s.startswith(("Storage","Ascribe","FakeRead","PlaceMention","nop","ConstEvalCounter"))]
    for j,line in seq:print('bb%d[%d]'%(a,j),line)
