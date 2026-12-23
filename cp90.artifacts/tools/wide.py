"""wide.py A B SET...: which pages change, and how much wider and taller they get."""
import json,re,sys
from shot import size as size2
from pathlib import Path
a,b,*S=sys.argv[1:]
def size(d):
    p=json.loads((d/'page.json').read_text()); t=p['timeline_panel']; m=(0,)+tuple(size2(t))
    ink=re.sub(r'data-(rv|tooltip)[-\w]*="[^"]*"','',t)
    return float(m[1]),float(m[2]),ink
for s in S:
    ch=[];n=0
    for d in sorted(Path(b,s).iterdir()):
        if not (Path(a,s,d.name)/'page.json').exists(): continue
        n+=1; x,y=size(Path(a,s,d.name)),size(d)
        if x[2]!=y[2]: ch.append((y[0]-x[0],y[1]-x[1],x[0],d.name))
    w=[c for c in ch if c[0]]; 
    print(s,n,'pages,',len(ch),'changed,',len(w),'with another width, mean',round(sum(c[0] for c in ch)/max(1,len(ch)),1),'px, widest',sorted(ch,reverse=True)[:5], 'taller',sum(c[1]>0 for c in ch))
    print('   ',' '.join(c[3].split('_')[0]+f'({c[0]:+.0f})' for c in ch)[:900])
