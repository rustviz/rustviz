"""Compare visible Book messages by panel and mark. Count SVG tooltips, not records."""
from read import *
b=Path(os.environ["B"])
before,after=sys.argv[1:3]
def tips(d,attribute):
    out={}
    for key in ("timeline_panel","code_panel"):
        ids=collections.Counter()
        for n in ET.fromstring(d[key]).iter():
            mark=n.get("data-rv-id")
            if not n.get(attribute):continue
            ids[mark]+=1
            out[key,mark,ids[mark]]=html.unescape(n.get(attribute)).strip()
    return out
with (b/(before+'-'+after+'-book-words.tsv')).open('w') as out:
    for attr in ('data-tooltip-text','data-tooltip-brief'):
        c=collections.Counter()
        for f in files(after):
            if f.parent.name!='book':continue
            x,y=(tips(get(b/m/'book'/f.name),attr) for m in (before,after))
            c['figures']+=1
            c['before']+=len(x)
            c['after']+=len(y)
            c['words before']+=sum(len(t.split()) for t in x.values())
            c['words after']+=sum(len(t.split()) for t in y.values())
            c['different']+=int(x!=y)
            for k in sorted(x.keys()|y.keys(),key=str):
                if x.get(k)==y.get(k):continue
                c["added" if k not in x else "deleted" if k not in y else "changed"]+=1
                print(attr,f.name[:-2],*k,x.get(k,""),y.get(k,""),sep='\t',file=out)
        print(attr,dict(c),"delta words",c['words after']-c['words before'])
