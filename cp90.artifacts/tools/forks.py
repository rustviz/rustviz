# forks.py OUT: dots whose text says that paths part, and how many pieces of the column's lines go on below them
import sys,json,re,html,glob,collections
def nums(s): return [float(x) for x in re.findall(r'-?[\d.]+',s)]
n=0
for f in sorted(glob.glob(sys.argv[1]+'/*/*/page.json')):
    s=json.load(open(f))['timeline_panel']
    cols=collections.defaultdict(list); dots=[]
    for m in re.finditer(r'<(\w+)\b([^>]*)>',s):
        t,a=m[1],m[2]; g=lambda k:(re.search(k+r'="([^"]*)"',a) or [0,''])[1]
        h=g('data-hash')
        if t=='polyline' and h: p=nums(g('points')); cols[h].append(p)
        if t=='line' and h: cols[h].append([float(g(k) or 0) for k in('x1','y1','x2','y2')])
        if t=='path' and h and 'tick' not in a: p=nums(g(' d')); cols[h].append(p)
        x=html.unescape(html.unescape(g('data-tooltip-text')))
        if t in('circle','g','use') and 'part here' in x: dots.append((h,g('data-rv-id'),x,a))
    for h,i,x,a in dots:
        cx=re.search(r'cx="([\d.]+)"',a); cy=re.search(r'cy="([\d.]+)"',a)
        if not cx: 
            k=s.index(a); cx=re.search(r'cx="([\d.]+)"',s[k:]); cy=re.search(r'cy="([\d.]+)"',s[k:])
        c=(float(cx[1]),float(cy[1])); on=0
        for p in cols[h]:
            if len(p)>=4:
                a1,b1=(p[0],p[1]),(p[-2],p[-1])
                for q,o in((a1,b1),(b1,a1)):
                    if abs(q[0]-c[0])<=4 and abs(q[1]-c[1])<1.5 and o[1]>q[1]+2: on+=1; break
        n+=1
        if len(sys.argv)>2 or on<2: print('/'.join(f.split('/')[-3:-1]),html.unescape(i),on,re.sub('<[^>]*>','',x)[:110])
print(n,'dots say so')
