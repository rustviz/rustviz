"""Corrupt one or both displayed styles, dispatch Chromium again and
read the fresh hover captures without relying on the producer census."""
from pathlib import Path
from collections import Counter
from observe_case import rb, base
import html,re,runpy,sys
from read import get
from links.svg_replays import words

here=Path(__file__)
browser=runpy.run_path(str(here.with_name("interval65-svg.py")))
alter=browser["alter"]
control=runpy.run_path(str(here.with_name("binding68-controls.py")))
paths,order=control["paths"],control["order"]


def reorder(text,styles,permutation):
    def value(name):
        return re.search(r'\b'+name+r'="([^"]*)"',text)[1]
    key="data-rv-proofs"
    raw=value(key)
    bounds=[list(map(int,re.fullmatch(r"(\d+):(\d+)-(\d+):(\d+)-(\d+)",p).groups()))for p in raw.split()]
    for style in styles:
        attr=("data-tooltip-text","data-tooltip-brief")[style]
        encoded=value(attr)
        old=html.unescape(html.unescape(encoded)).encode()
        k=1+style*2
        parts=[old[p[k]:p[k+1]]for p in bounds]
        assert b" ".join(parts)==old and len(parts)==len(permutation)==7
        new=[parts[i]for i in permutation]
        cursor=0
        for p,s in zip(bounds,new,strict=True):
            p[k:k+2]=[cursor,cursor+len(s)]
            cursor+=len(s)+1
        replaced=html.escape(html.escape(b' '.join(new).decode(),quote=False))
        text=text.replace(attr+'="'+encoded+'"',attr+'="'+replaced+'"')
    changed=" ".join("{}:{}-{}:{}-{}".format(*p)for p in bounds)
    return text.replace(key+'="'+raw+'"',key+'="'+changed+'"')


def cases(root):
    seen=set()
    for name,bid,stores in control["examples"]:
        b=control["inputs"](root,name,bid)
        rule=paths if name.startswith("or_")else order
        category=paths.MISROUTED if rule is paths else order.ISSUE
        raw=get(root/(name+".rs.z"))["timeline_panel"]
        for t,ids,side,parts in control["observed"](b,rule):
            if (ids[0]if rule is order else ids[-1])not in stores:continue
            m=t.m
            def case(text,what,expected):
                return name,text,what,m,rule.inspect,category,expected
            if (name,m.id)not in seen:
                yield case(raw,"control",[])
                seen.add((name,m.id))
            if rule is order:
                # Keep the reservation/activation/end phrase together.
                for styles in ([0],[1],[0,1]):
                    for seq in [[3,4,5,2,0,1,6],[0,3,4,5,1,2,6],[2,0,1,3,4,5,6]]:
                        new=alter(raw,m,lambda text:reorder(text,styles,seq))
                        yield case(new,"order "+str(seq)+str(styles),styles)
                for s in (0,1):
                    for a,z in (("Some part","None part"),("push","drop"),("last direct use","next direct use")):
                        yield case(alter(raw,m,words(s,a,z)),a+str(s),[s])
            else:
                head,phrases=parts
                for style,body in enumerate(phrases):
                    old=head+(" ".join(body) if isinstance(body,tuple)else body)
                    if head:
                        new=old.replace("first pattern","third pattern").replace("second pattern","fourth pattern")
                        yield case(alter(raw,m,words(style,old,new)),"pattern "+str(style),[style])
                    if side=="source":
                        new=old.replace("x gets","z gets").replace("y gets","z gets")
                    elif "unconditional" in side:
                        new=old.replace(" a "," b ").replace(" a."," b.")
                    else:
                        new=old.replace("from a","from z").replace("from b","from z")
                    assert new!=old,old
                    yield case(alter(raw,m,words(style,old,new)),"place "+str(style),[style])


if __name__=="__main__":
    main=browser["main"]
    main.__globals__["cases"]=cases
    main(base/sys.argv[1])
