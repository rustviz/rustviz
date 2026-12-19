"""Audit actual targets from final SVG, without trusting RV's placement verdict."""
from read import *
import re, gzip
from collections import Counter,defaultdict

def label(s):
    return (s or '').split('@b')[0].split('\ue000')[0].strip().lstrip('*')
def subject(r):
    f=r['fact']; k=f['kind']
    if k=='Result' and isinstance(f.get("via"),dict) and 'Deref' in f['via']:
        return f["via"]["Deref"]["receiver"]
    if k in ('Consumed','Move','Copy','Output'):return f.get('source')
    if k in ('Drop','CheckedUse','NoPayload','StorageEnd','FieldsMoved','Join','Access'):return f.get('place')
    if k in ('Store','Parameter','WriteThrough','Constant','Yielded','Result','Signature'):return f.get('dest')
    if k in ('CallerBoundary','LastUse','HeldThrough'):return f.get('holder')
    if k in ('MacroInput','Borrow','Reserve','Activate','End','HeldThrough','Duration'):
        l=f['loan']
        return (l.get('via') or {}).get('base',l['source'])
    if k=='Handoff':
        d=f['delivery']
        if not d['source_side'] and 'Binding' in d['destination']:
            return d['destination']['Binding']['dest']
        for u in d['origin'].values() if type(d['origin'])==dict else ():
            for tag in ('place','source','part'):
                if tag in u:return u[tag]
def nodes_in_panel(d,panel):
    root=ET.fromstring(d[panel+'_panel'])
    byid={};hidden=set()
    def walk(n,skip):
        skip=skip or bool(re.search(r'(?:display\s*:\s*none|visibility\s*:\s*hidden|opacity\s*:\s*0(?:$|;))',n.get('style',''))) or n.get('opacity')=='0' or n.get("visibility")=="hidden" or n.get('display')=='none' or n.get('pointer-events')=='none'
        if skip:hidden.add(n)
        for token in n.get('data-rv-proofs','').split():
            i=int(token.split(':')[0])
            assert i not in byid
            byid[i]=n
        for c in n:walk(c,skip)
    walk(root,False)
    return root,byid,hidden
def evaluate(d):
    a=d['audit']
    root,byid,hidden=nodes_in_panel(d,'timeline')
    headers={}
    pos=defaultdict(list)
    labelled=defaultdict(set)
    width=float(root.get('width').removesuffix('px'))
    height=float(root.get('height').removesuffix('px'))
    for n in root.iter():
        if n.get('data-rv-kind')=='header':
            headers[n.get('data-hash') or ('tmp'+n.get('data-rv-temporary',''))]=(label(n.get('data-rv-var')),float(n.get('x')))
        if n.get('data-rv-kind')=='dot':
            circle=next((c for c in n.iter() if c.get('cx') and c.get('cy')),None)
            if circle is not None:pos[circle.get('cx'),circle.get('cy')].append(n)
            m=re.match(r'(\d+):',n.get('data-rv-site',''))
            if m:labelled[int(m[1])].add(label(n.get('data-rv-var')))
    for r in a['records']:
        if r['panel']!='timeline':continue
        n=byid.get(r['id'])
        if n is None:yield r,'absent','';continue
        if n in hidden or 'tooltip-trigger' not in n.get('class','').split():yield r,'hidden',''
        for style,attr,span in [('explain','text','range'),('brief','brief','brief_range')]:
            lo,hi=r[span]
            if html.unescape(n.get('data-tooltip-'+attr,'')).encode()[lo:hi]!=r[style].encode():yield r,'range',style
        kind=r['fact']['kind']
        if n.get('data-rv-kind')=='dot':
            h=n.get('data-hash') or ('tmp'+n.get('data-rv-temporary',''))
            var=label(n.get('data-rv-var'))
            circle=next((c for c in n.iter() if c.get('cx') and c.get('cy')),None)
            if circle is None:yield r,'not circle',n.tag;continue
            x=float(circle.get('cx'));y=float(circle.get('cy'))
            if not (0<x<width and 0<y<height and float(circle.get('r',0))>0):yield r,'bounds',(x,y,width,height)
            if h not in headers:yield r,'no header',h
            elif abs(headers[h][1]-x)>0.1 and '#occ-' in r['mark']:yield r,'off column',headers[h]
            stack=pos[circle.get('cx'),circle.get('cy')]
            if stack and stack[-1]!=n and any(a.get('class') for a in stack[stack.index(n)+1:]):yield r,'overlaid',stack[-1].get('data-rv-id')
            q=subject(r)
            if type(q)==dict and not r.get('capture') and q.get('name'):
                name=label(q['name'])
                while name:
                    if name in labelled[r['body']]:
                        if name!=var:yield r,'check column',name
                        break
                    shorter=re.sub(r'(?:\[[^\[\]]*\]|\.[^.\[\]]+)$','',name)
                    if shorter==name:break
                    name=shorter
        if n.get('data-rv-kind')=='arrow' and kind in ('Result','Relay'):
            fact=r['fact'];callee=fact.get('callee')
            source=n.get('data-rv-var')
            var=label(source);to=label(n.get('data-rv-to'))
            via=fact.get('via')
            tag=via if isinstance(via,str) else next(iter(via or {}),'')
            edge=n.get('data-rv-effect','')
            witness=re.search(r'bb[0-9]+\[[0-9]+\]',r['witness'])
            # A call serving an outer arrow does not establish an
            # arrow for its argument. Check the attached MIR event,
            # and require a matching operation at each end.
            if not witness or (edge and '@'+witness[0] not in edge):
                yield r,'wrong operation',edge
            if kind=='Relay':
                yield r,'relay on arrow',callee
                continue
            if tag=='Selection':
                selected=via[tag]
                src=label(selected['input']['name'])
                ok=(var==src or src.startswith(var+'.') or src=='the indexed element of '+var) and selected['call'] in r['witness']
            elif var=='return':
                ok=tag in ('FormattedReturn','VectorReturn','IntegerCast') and fact['dest']['id']['local']==0
            elif var.startswith('(temporary'):
                ok=tag in ('Payload','Portion','Projection')
            else:
                ok=(var==callee or var.endswith('::'+callee) or callee.endswith('::'+var)
                    or (source,callee) in (('+','add'),('-','neg'),('*','mul'),('&','bitand'))
                    or (callee=='the closure' and 'closure@' in r['evidence'] and '::call' in r['evidence'] and '@'+witness[0] in edge)
                    or ('::' in var and '::' in callee and callee.rsplit('::',1)[1]==var.rsplit('::',1)[1]
                        and '@'+witness[0] in edge and '::'+callee.rsplit('::',1)[1]+'(' in r['evidence']))
            if not ok:yield r,'check arrow',callee
            dest=label(fact['dest']['name'])
            if to=='caller':ok=fact['dest']['id']['local']==0 or dest==to
            elif to.startswith('(temporary'):ok=tag in ('Temporary','ForFormatting') or (tag=='Portion' and dest.endswith(' of a temporary'))
            else:ok=dest==to or dest.startswith(to+'.') or dest.startswith(to+'[') or dest.endswith(' '+to) or bool(re.search(' of '+re.escape(to)+r'(?:\[\d+\])+$',dest))
            if not ok:yield r,'check destination',dest
        if kind=='Consumed' and n.get('data-rv-kind')!='dot':yield r,'consequence away',''
def main():
    m=sys.argv[1];b=Path(os.environ['B']);root=b/m
    count=Counter();required=Counter();temp=Counter()
    with gzip.open(b/(m+'-visibility.tsv.gz'),'wt') as out:
        for file in files(m):
            name=str(file.relative_to(root))[:-2];d=get(file)
            if not d.get('audit'):continue
            a=d['audit']
            used={o['proof'] for o in a['obligations']}
            tag='book' if name.startswith('book/') else 'combo' if name.startswith('combos/') else 'rest'
            tmp={r['mark'] for r in a['records'] if r['mark'].startswith('(temporary)@')}
            temp[tag,'marks']+=len(tmp);temp[tag,'drawings']+=bool(tmp)
            for r,problem,details in evaluate(d):
                count[problem]+=1
                if r['id'] in used:required[problem]+=1
                print(name,r['id'],int(r['id'] in used),problem,details,r['mark'],r['fact']['kind'],r['explain'],sep='\t',file=out)
    print(count,required,temp,sep='\n')
if __name__=='__main__':main()
