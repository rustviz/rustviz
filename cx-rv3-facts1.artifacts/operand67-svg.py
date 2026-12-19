"""Run the viewer on genuine reordered or falsified SVG attributes."""
from pathlib import Path
import runpy,sys
from read import get
from observe_case import base
from links.svg_replays import words
import rv3_operand_order as op

here=Path(__file__)
helper=runpy.run_path(str(here.with_name('relay66-svg.py')))
browser=helper["browser"]
check=runpy.run_path(str(here.with_name('operand67-controls.py')))
alter=helper["alter"]
swap=helper["swap"]


def cases(root):
    for name,bid,j,cat in check["sites"]:
        b=check["inputs"](root,name,bid)
        t,ids,parts=check["select"](b,j,cat)
        m=t.m
        bad=op.QUESTION if cat=='q' else op.TEMPORARY
        svg=get(root/(name+'.rs.z'))["timeline_panel"]
        def trial(text,test,expected):
            return name,text,test,m,op.inspect,bad,expected
        yield trial(svg,"control",[])
        pairs=([parts[:2],parts[1:3]] if cat=="q" else [parts[-2:]]+([parts[:2]] if len(parts)==3 else []))
        for pair in pairs:
            if any(sum(pair[0][s])!=pair[1][s][0] for s in (1,2)):
                # Two Box drops can separate the receipt and the return.
                assert cat=="q" and name.endswith("projected_place")
                continue
            positions=[]
            for s in (0,1):
                def word(ref):
                    a,n=ref[s+1]
                    return " ".join("".join(item)for item in t.words[s][a:a+n])
                positions.append(list(map(word,pair)))
            for styles in ([0],[1],[0,1]):
                changed=alter(svg,m,lambda text:swap(text,positions,styles))
                yield trial(changed,"reversed "+str(pair[0]),styles)
        if cat=="t":
            for s in (0,1):
                for old,new in [("String","Object"),("Deref","Index"),("slice","array")]:
                    changed=alter(svg,m,words(s,old,new))
                    yield trial(changed,"different "+old+" style "+str(s),[None])


if __name__=="__main__":
    main=browser["main"]
    main.__globals__["cases"]=cases
    main(base/sys.argv[1])
