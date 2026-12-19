"""CP58 complement to the original CP57 siblings tests. The two exits
of find have separate explicit predicates now. Test the same damage,
require exact alternate citations and test the new predicates too."""
from pathlib import Path
import sys
A=Path(__file__).parent
sys.path[:0]=[str(A/"links"),str(A/"links-o")]
from observe_case import counts, replace

name=sys.argv[2]
assert name in ("siblings-controls","siblings-svg")
f=A/"links-o"/(name+".py")
code=f.read_text()
def sub(a,z):
    global code
    assert code.count(a)==1,a
    code=code.replace(a,z)

first="On each pass where copy.is_empty() is false, copy"
if name=="siblings-controls":
    sub('a = test("for_break_drops", 3, 85, "drop whole")', '''a = Trial(everything, "for_break_drops", 3, 85, expect="drop whole")
assert a.claim==[(85,121),[(57,[0,2],[0,2])],"drop whole"]
a.detach(0)
m=a.d.marks[57]
a.reject([(a.d.marks,57,replace(m,role="call"))],"role")
a.wording("copy.is_empty() is false", "copy.is_empty() is true",0)
a.wording("copy.is_empty() is false", "w.is_empty() is false",0)
a.wording(", copy goes out",", w goes out",0)
r=Trial(everything,"for_break_drops",3,41,expect="retained drop at a distinct exit")
r.detach(0)
rival_words(r,58,"copy.is_empty()","copy.len()")
r.reject([(r.d.hir,"jump",[])],"no written break")
''')
    sub('a.wording("On this path, copy", "copy")', '''a.wording(first, "copy", 0)
# If BOTH styles lose the heading, require a proof of the two different exits.
assert all(first in text for text in m.words)
a.d.marks[57]=replace(m,words=[text.replace(first,"copy") for text in m.words])
b=a.read()
for (i,j),p,q in [((85,121),57,58),((41,118),58,57)]:
    claim=[(i,j),[(p,[0,2],[0,2]),(q,[0,1],[0,1])],"retained drop at a distinct exit"]
    assert [b.conclusions[n] for n in b.reasons[i]]==[claim]
    assert b.reasons[j]==b.reasons[i]
    counts["both exits"]+=1
a.d.marks[57]=m
''')
    sub('rival_words(a, 58, "copy.is_empty()", "copy.len()")\na.reject([(a.d.hir, "jump", [])], "no written break")','''m2=a.d.marks[58]
previous=a.d.hir["jump"]
for kind in ("rival","jump"):
    if kind=="rival":
        a.d.marks[58]=replace(m2,words=[w.replace("copy.is_empty()", "copy.len()") for w in m2.words])
    else:
        a.d.hir["jump"]=[]
    b=a.read()
    assert not b.reasons[41] and not b.reasons[118]
    assert [b.conclusions[k] for k in b.reasons[85]]==[a.claim]
    counts["independent "+kind]+=1
    a.d.hir["jump"]=previous
    a.d.marks[58]=m2
''')
else:
    sub('("On this path, copy", "copy")','(first,"copy"), (first, "On each pass where copy.is_empty() is true, copy"), (first,"On each pass where copy.is_empty() is false, w")')
    sub('3, 85, (0, [58])','3, 41, 0')
    sub('("copy.is_empty()", "copy.len()")], 58','("copy.is_empty()", "copy.len()")]')
exec(compile(code,str(f),"exec"),globals())
