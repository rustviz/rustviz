"""The previous negative on the second arm of shadow_match_arm now has
a complete guarded pair. Keep all unrelated negatives and adversarial
trials. Verify the exact three statements independently and add the
same full challenge battery as the other guards. The untouched suite
also runs on the previous product.
"""
from pathlib import Path

script=Path(__file__).resolve().parent/"links-o"/"guardarms-controls.py"
src=script.read_text()
old="    assert not b.reasons[n]\nsummary()"
assert src.count(old)==1
new="""    if (p,k,n)==("shadow_match_arm",3,42):
        idx,=b.reasons[n]
        group,cs,reason=b.conclusions[idx]
        assert reason=="guard reference on success and resuming match" and group==(32,46,42)
        issue,pass_end,fail_end=(b.events[i] for i in group)
        assert issue["loan"]==pass_end["loan"]==fail_end["loan"]==4
        assert issue["at"]==[6,1] and issue["place"]==dict(local=2,projection=[dict(downcast=1),dict(field=0)])
        assert pass_end["at"]==[7,3] and pass_end["successor"]==[7,4]
        assert fail_end["at"]==[6,7] and fail_end["successor"]==[8,0]
        assert len(cs)==3 and cs[0][0]==cs[1][0]!=cs[2][0]
        for (target,e,r),(cue,lane,pos) in zip(cs,[
            ("In the Some arm, ","13.0",0),("When matching Some and n > 2, ","13.0",1),
            ("When matching Some and (n > 2) is false, ","13.1",0)],strict=True):
            m=d.marks[target]
            assert m.line==9 and m.column=="opt" and m.hit and m.lane==lane and e==r==[pos,1]
            assert m.binding and (m.binding.body,m.binding.local)==(3,2)
            assert all(cue in text and "Some part of opt" in text for text in m.words)
    else:
        assert not b.reasons[n]
check("shadow_match_arm",3,42,1,"Some part of opt")
summary()"""
exec(compile(src.replace(old,new),str(script),"exec"),globals())
