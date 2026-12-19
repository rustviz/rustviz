"""Follow the clone action to its current physical carrier and
challenge the newly explicit path on both receiver clauses.
"""
from pathlib import Path
import sys
from svg_replays import read, base

def update(stem,*,source=False):
    folder="links-o" if stem=="inputs-controls" else "links"
    src = Path(__file__).parent/folder/(stem+".py")
    script = src.read_text()
    if stem=="index-receivers-svg":
        name = "crfix2_twophase_index"
        b = read(base/sys.argv[1], name, 3)
        claim, = [b.conclusions[k] for k in b.reasons[15]]
        assert claim[1][1]==(5,[2,1],[2,1])
        assert b.events[15]["at"]==[5,10]
        for n,role,wants in [(5,"dot",True),(8,"call",False)]:
            m = b.d.marks[n]
            assert m.role==role and m.line==5 and m.column=="v" and m.hit
            el, = [e for e in b.d.panel.iter() if e.get("data-rv-id")==m.id]
            for attr in ("text","brief"):
                raw=el.get("data-tooltip-"+attr)
                assert bool("clone" in raw)==wants
                if wants:
                    assert raw.index("v[0]")<raw.index("clone")<raw.rindex("push")
                else:
                    assert "push" in raw
        old='    ("crfix2_twophase_index", 3, 15, 1, [("clone", "take"), "hidden"], 8),'
        new='''    ("crfix2_twophase_index", 3, 15, 1, [("clone", "take"), "hidden"]),
    ("crfix2_twophase_index", 3, 15, 1, ["hidden"], 8),'''
        if old in script:
            assert script.count(old)==1
            script=script.replace(old,new)
        assert script.count(new)==1
    elif stem=="inputs-controls":
        old='        words[j] = words[j].replace(old, "When missing is false, " + old.lower())'
        new='''        phrase = old
        if old not in words[j]:
            assert (name, owner, index) == ("same_name_bindings_1400", 3, 34)
            phrase = "In the Some arm, " + old.lower()
            assert words[j].count(phrase)==1
            if j==0:
                a.wording("In the Some arm", "In the None arm")
        words[j] = words[j].replace(phrase, "When missing is false, " + old.lower())'''
        assert script.count(old)==1
        script=script.replace(old,new)
    else:
        raise KeyError(stem)
    return script if source else compile(script,str(src),"exec")

if __name__=="__main__":
    exec(update(sys.argv[2]))
