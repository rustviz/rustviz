"""Exercise all worker jump predicates plus the additional CP58 exit.
Compare the independently derived jump proof to the combined result.
Use batch-controls.py on CP57 to run the unmodified original control."""
from pathlib import Path
from observe_case import Trial as Original

class BothArrivals(Original):
    def check_production(self, full, name, owner, index):
        assert (name,owner,index)==("for_break_drops",3,91)
        ids,refs,reason=self.claim
        assert ids==(91,) and reason=="scope end at written break" and len(refs)==1
        n,x,y=refs[0]
        first=self.d.marks[n]
        assert first.line==7 and first.binding and first.hit and x==y==[0,1]
        assert all(t.startswith("In the if copy.is_empty() branch, copy goes out of scope.") for t in first.words)
        second,=[i for i,m in enumerate(self.d.marks) if m.line==11 and
                 m.binding==first.binding and m.hit and m.role=="dot" and not m.lane and
                 all(t.startswith("On each pass where copy.is_empty() is false, copy goes out of scope.")
                     for t in m.words)]
        assert [full.conclusions[i] for i in full.reasons[index]]==[
            [ids, refs+[(second,[0,1],[0,1])], "lexical end at a distinct exit"]]
        print("b3 #91 checked both arrivals",n,second)

f=Path(__file__).parent/"links/jumps-controls.py"
code=f.read_text()
old='trial("for_break_drops", 3, 91, "copy.is_empty()", "w.is_empty()")'
assert code.count(old)==1
exec(compile(code.replace(old,old[:-1]+", via=BothArrivals)"),str(f),"exec"),globals())
