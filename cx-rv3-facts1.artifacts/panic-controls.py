"""Counterexamples on both modes of reached targets and on rustc's source of the label."""
from observe_case import *
from rv3_panic_paths import inspect
from copy import deepcopy
rb.args.examples=Path(__file__).parent/"review51"
tag=sys.argv[1]
def get(tag,name):
    d=rb.Drawing(base/("review51-"+tag),next((base/("review51-"+tag)).rglob(name+"_*.rs.z")))
    inspect(d)
    return d
def negative(d,m,sentence,issue):
    assert m.hit
    saved=d.marks
    for i in (0,1):
        words=list(m.words)
        assert words[i]!=sentence
        words[i]=sentence
        d.marks=[replace(x,words=words) if x is m else x for x in saved]
        d.issues=[]
        inspect(d)
        assert [(x["issue"],x["style"],x["reached"]) for x in d.issues]==[(issue,i,True)],d.issues
        counts[issue,i]+=1
    d.marks=saved
    d.issues=[]
def pick(d,id):
    return only(x for x in d.marks if x.id==id)
if len(sys.argv)>2:
    for name in ("a18","a20","a21","a22"):
        d=get(sys.argv[2],name)
        assert d.issues
        print("Before",name,Counter(x["issue"]for x in d.issues))
for name in ("a18","a20","a21","a22"):
    d=get(tag,name)
    assert not d.issues
    counts['original']+=1
    if name=='a18':
        lane=pick(d,'s@L4:branch_line:full_privilege')
        negative(d,lane,'In the if branch, s owns its String.','assertion described as written branch')
        call=pick(d,'s@L5:call:pass_by_static_reference')
        negative(d,call,'len borrows s immutably. The other branch diverges and cannot reach this borrow.',
                 'assertion diverging alternative')
        move=pick(d,'s@L6:dot:move')
        negative(d,move,'When r.len() > 1, s’s resource has moved to t. You can’t use s.',
                 'conditional move after assertion')
        # This guard must rely on the standardized diagnostic facts.
        raw=d.bodies[3]['blocks'][6]
        for key,repl in (("failure_macro","custom"),("panic_target","NotAPanic"),("checked_targets",[])):
            old=raw[key];assert repl!=old;raw[key]=repl
            d.stats.clear()
            inspect(d)
            assert not d.stats['assertion lanes'] and not d.stats['move after assertions'],d.stats
            counts["withheld "+key]+=1
            raw[key]=old
    if name=='a22':
        negative(d,pick(d,'v@L5:dot:move'),'On this path, v’s resource has moved to w.',
                 'conditional move after assertion')
    if name=='a20':
        negative(d,pick(d,'msg@L3:call:pass_by_static_reference'),
                 'When n < 0, on unwind, the immutable borrow of msg ends.','cleanup-only narration')
    if name=='a21':
        negative(d,pick(d,'s@L5:call:pass_by_static_reference'),
                 'If the call unwinds, Rust checks a drop flag before dropping s.','cleanup-only narration')
print(counts)
