"""textdiff.py A B SET... [-v N]: the texts of arrows, signs and dots, old pages against new, by what they are."""
import json,re,sys,html
from pathlib import Path
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
def norm(n): return re.sub(r'@b\d+_p\d+','',re.sub('[\ue000-\uf8ff]','',n))
def texts(d):
    t=json.loads((d/'page.json').read_text())['timeline_panel']; out=defaultdict(set)
    for tag in re.findall(r'<g?[^>]*data-rv-id="[^"]*"[^>]*>',t):
        g=lambda a:html.unescape((re.search(f' {a}="([^"]*)"',tag) or [0,''])[1])
        k=g('data-rv-kind')
        if k not in('arrow','call','fn','dot'): continue
        x=re.sub('<[^>]*>','',html.unescape(g('data-tooltip-text')))
        out[(k,g('data-rv-event') if k=='arrow' else '',norm(g('data-rv-var')),norm(g('data-rv-to')),int(g('data-rv-line') or 0))].add(x)
    return out
def one(a):
    A,B,s,n=a
    try: x,y=texts(Path(A,s,n)),texts(Path(B,s,n))
    except FileNotFoundError: return n,[],0
    return n,[(k,sorted(x[k]),sorted(y[k])) for k in y if k in x and x[k]!=y[k]]+[(k,None,sorted(y[k])) for k in y if k not in x and (y[k]=={''})],len(y)
if __name__=='__main__':
    a=sys.argv[1:]; v=20
    if '-v' in a: i=a.index('-v'); v=int(a[i+1]); del a[i:i+2]
    A,B,*S=a; J=[(A,B,s,d.name) for s in S for d in sorted(Path(B,s).iterdir()) if d.is_dir()]
    C=Counter();E=defaultdict(list);tot=0
    with ProcessPoolExecutor(6) as ex:
        for n,l,m in ex.map(one,J,chunksize=16):
            tot+=m
            for k,x,y in l:
                c=(k[0],'new without text' if x is None else 'text gone' if y==[''] else 'text new' if x==[''] else 'other text'); C[c]+=1; E[c].append((n,k,x,y))
    print(tot,dict(C))
    for c,l in E.items():
        print('==',c,len(l)); step=max(1,len(l)//v)
        for n,k,x,y in l[::step][:v]: print('  ',n,*k); print('      -',x); print('      +',y)
