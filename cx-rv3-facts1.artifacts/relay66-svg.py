"""Put the old order back in the SVG, one style at a time and together.
Keep the proof ranges usable by the viewer. Reader receives only the
two panels, rerun pointer observations, and the compiler export.
"""
from pathlib import Path
import sys,runpy,html,re
from read import get,ET
from observe_case import base,only,rb
import rv3_result_order as relay
import rv3_write_order as write
from links.svg_replays import words
here=Path(__file__)
checks=runpy.run_path(str(here.with_name("relay66-controls.py")))
browser=runpy.run_path(str(here.with_name("interval65-svg.py")))
alter=browser["alter"]
attr=("data-tooltip-text","data-tooltip-brief")
choices=dict(result=checks["relay"],generated=checks["generated"],indirect=checks["assigned"]+checks["passed"])

def physical(svg):
    return {q.get("data-rv-id"):q for q in ET.fromstring(svg).iter()
            if q.get("data-rv-id") and q.get("data-tooltip-text")}

def field(text,name):
    return re.search(r'\b'+name+r'="([^"]*)"',text)[1]

def swap(text,positions,styles):
    encoded=field(text,"data-rv-proofs")
    spans=[list(map(int,re.fullmatch(r'(\d+):(\d+)-(\d+):(\d+)-(\d+)',p).groups()))
           for p in encoded.split()]
    for s in styles:
        before=field(text,attr[s])
        raw=html.unescape(html.unescape(before)).encode()
        start=1+2*s
        chunks=[raw[p[start]:p[start+1]].decode() for p in spans]
        assert " ".join(chunks).encode()==raw,(raw,chunks)
        a,n=positions[s]
        i,j=chunks.index(a),chunks.index(n)
        assert i+1==j and chunks.count(a)==chunks.count(n)==1
        chunks[i],chunks[j]=chunks[j],chunks[i]
        cursor=0
        for p,part in zip(spans,chunks,strict=True):
            p[start]=cursor
            cursor+=len(part.encode())
            p[start+1]=cursor
            cursor+=1
        new=" ".join(chunks)
        old=attr[s]+'="'+before+'"'
        text=text.replace(old,attr[s]+'="'+html.escape(html.escape(new,quote=False))+'"')
    updated=" ".join("{}:{}-{}:{}-{}".format(*p)for p in spans)
    return text.replace('data-rv-proofs="'+encoded+'"','data-rv-proofs="'+updated+'"')

def switch(svg,a,b,styles):
    # A genuine attachment-only mutation. Neither set of words changes.
    src=physical(svg)
    for s in styles:
        old,other=(src[m.id].get(attr[s])for m in (a,b))
        for m,x,y in [(a,old,other),(b,other,old)]:
            svg=alter(svg,m,words(s,html.escape(x,quote=False),html.escape(y,quote=False)))
    return svg

def cases(root,sites):
    for name,owner,*ids in sites:
        b=checks["inputs"](root,name,owner)
        svg=get(root/(name+".rs.z"))["timeline_panel"]
        t,parts=checks["select"](b,ids)
        m=t.m
        if len(ids)==6:
            yield name,svg,"control",m,write.inspect,write.MISPLACED,[]
            # One of the existing marks for another value on that row.
            other=only(v.m for v in b.lines[m.line] if v.m.role=="dot"and
                       ("temporary"in v.m.words[0] if owner==10 else "moved into ok" in v.m.words[0]))
            assert other
            _,_,producer,formal,fn=only(row for row in write.arguments(b,list(write.payloads(b))) if row[1]==ids)
            for s in ([0],[1],[0,1]):
                yield name,switch(svg,m,other,s),"other owner",m,write.inspect,write.MISPLACED,s
            for s in (0,1):
                for label,old,new in (
                    ("formal",formal+" in "+fn,"_wrong in "+fn),("function",formal+" in "+fn,formal+" in nowhere"),
                    ("producer",producer+"’s result" if s else "result of "+producer,"some other result"),
                    ("payload","success payload" if s else "value extracted","first operand")):
                    changed=alter(svg,m,words(s,old,new))
                    yield name,changed,label,m,write.inspect,write.MISPLACED,[s]
            continue
        checker,bad=(relay.inspect,"result before input") if len(ids)==3 else (write.inspect,write.REVERSED)
        yield name,svg,"control",m,checker,bad,[]
        positions=[]
        for s in (0,1):
            seq=t.words[s]
            positions.append(["".join(seq[p[s+1][0]]) for p in parts[-2:]])
        # The changed sentences can both be on the call whose
        # receiver is visible on the dot (or conversely).
        docs=physical(svg)
        def on(x):
            return (x.get("data-hash"),x.get("cx")or x.get("x"),x.get("cy")or x.get("y"))
        raw=only(q for q in b.d.marks if q.id in docs and q.role in ("dot","call")
                 and on(docs[q.id])==on(docs[m.id])and all(
                     " ".join(pair)in html.unescape(docs[q.id].get(attr[s],""))
                     for s,pair in enumerate(positions)))
        assert raw,(name,m.id,positions)
        for s in ([0],[1],[0,1]):
            changed=alter(svg,raw,lambda x:swap(x,positions,s))
            yield name,changed,"adjacent",m,checker,bad,s
        if len(ids)==2 and len(parts)>2:
            # Dropping just the viewer insertion order must also
            # expose the misordered reborrow/use on the merged hit.
            call=only(q for q in b.d.marks if q.id in docs and q.role=="call"
                      and on(docs[q.id])==on(docs[m.id]) and docs[q.id].get("data-rv-before"))
            assert call
            changed=alter(svg,call,lambda t:re.sub(r' data-rv-before="[^"]+"','',t))
            yield name,changed,"late start",m,checker,bad,[0,1]

def run(root,sites):
    main=browser["main"]
    main.__globals__["cases"]=lambda r:cases(r,sites)
    previous=rb.args.view
    try:
        main(root)
    finally:
        rb.args.view=previous
if __name__=="__main__":
    if len(sys.argv)>2:run(base/sys.argv[1],choices[sys.argv[2]])
    else:
        run(base/sys.argv[1],checks["relay"]+choices["indirect"])
        run(base/("generated-"+sys.argv[1]),checks["generated"])
