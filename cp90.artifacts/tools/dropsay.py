"""dropsay.py DIR... [-v N]: the triangle of each dot against its text."""
import json,re,sys,html
from pathlib import Path
from collections import Counter,defaultdict
a=sys.argv[1:]; v=8
if '-v' in a: i=a.index('-v'); v=int(a[i+1]); del a[i:i+2]
C=Counter();E=defaultdict(list)
for D in a:
  for d in sorted(Path(D).iterdir()):
    if not (d/'page.json').exists(): continue
    t=json.loads((d/'page.json').read_text())['timeline_panel']
    ticks={}
    for m in re.finditer(r'<g data-hash="(\d+)" class="tick" data-rv-drop="(\w+)"[^>]*><circle cx="([\d.]+)" cy="([\d.]+)"',t): ticks[(m[1],float(m[4]))]=m[2]
    for tag,rest in re.findall(r'(<(?:g|circle)[^>]*data-rv-kind="dot"[^>]*>)\s*((?:<circle[^>]*>)?)',t):
        g=lambda k,s=tag:html.unescape((re.search(f' {k}="([^"]*)"',s) or [0,''])[1])
        x=re.sub('<[^>]*>','',g('data-tooltip-text')); c=(g('data-hash'),float(g('cy') or g('cy',rest) or 0))
        drop=g('data-rv-drop') or '-'; tick=ticks.get(c,'-')
        say='may' if re.search(r'[Ii]f (it|\S+) still ha[sd]|Whatever is left|what is left',x) else 'yes' if re.search(r'(is|are) dropped|dropped with it',x) else 'no'
        cond=bool(re.search(r'\b(When|In the|On|If)\b',x))
        k=(drop,tick,say); C[k]+=1; E[k].append((d.name,g('data-rv-var'),g('data-rv-line'),x))
for k,n in sorted(C.items(),key=lambda x:-x[1]):
    print(n,'dot',k[0],'tick',k[1],'text',k[2])
    if k in(('-','-','no'),('true','-','yes')): continue
    s=max(1,len(E[k])//v)
    for e in E[k][::s][:v]: print('     ',*e)
