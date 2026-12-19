"""Compare two actual release renders and browser results.

This is an inventory of changes, never the event reader. Proof citations
help reviewers look up the exact instructions behind changes. Mark IDs
and ordinals are addresses within a diagram, not evidence that an event
took place. Count missing/replaced IDs conservatively on both sides. Store
the unabridged old and new strings, including reachable merged tooltips.
"""
import csv,gzip,hashlib,html,json,os,re,sys
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import xml.etree.ElementTree as ET
from read import get
B=Path(os.environ['B'])
old,new,dest=sys.argv[1:4]
base=Path(os.environ.get("EARLIER_ROOT",B))
text_props={"data-tooltip-text","data-tooltip-brief"}
plans={"data-rv-before","data-rv-proofs"}
hashof=lambda s:hashlib.sha256(s.encode()).hexdigest()

def kind(q):
    v=q['fact']
    if v['kind']=='Caption' and isinstance(v.get('label'),dict):
        return "Caption/"+next(iter(v['label']))
    return v['kind']

def marks(d,hover):
    panel=d['timeline_panel']
    assert hover['hash']==hashof(panel)
    targets=dict(hover['list'])
    assert len(targets)==len(hover['list'])
    i=-1
    assert not d['audit']['errors'],d['audit']['errors'][:1]
    facts=defaultdict(list)
    for q in d['audit']['records']:
        assert q['panel']=='timeline'
        facts[q['node']].append(q)
    result={}
    seen=Counter()
    inherited=[]
    positions=defaultdict(list)
    elements=list(ET.fromstring(panel).iter())
    nodes={}
    for no,n in enumerate(elements):
        name=n.get('data-rv-id')
        if not name:
            assert not n.get('data-tooltip-text')
            continue
        i+=1
        nodes[i]=n
        seen[name]+=1
        key=(name,seen[name])
        raw=[html.unescape(n.get(k,'')) for k in ("data-tooltip-text","data-tooltip-brief")]
        assert bool(raw[0])==bool(raw[1])
        hit={}
        if i in targets:
            h=targets.pop(i)
            assert name==h['id'] and len(h['words'])==2 and all(h['words']),(name,h)
            hit=dict(target=i,words=h['words'],hit=h.get('hit'),over=h.get('over'))
            point=next((y for y in n.iter() if y.tag.rsplit("}",1)[-1] in ('use','circle')),n)
            pos=(point.get("cx",point.get("x")),point.get("cy",point.get("y")),n.get("data-hash"),
                 n.get("data-rv-var"),n.get("data-rv-line"))
            role=n.get("data-rv-kind")
            if raw[0]:
                positions[pos].append((i,role,h["words"]))
            else:
                inherited.append((pos,role,hit,name))
        else:
            assert not raw[0] and no not in facts,(name,i)
        proof=[]
        for q in facts.pop(no,[]):
            assert q['mark']==name
            proof.append([q['body'],q['witness'],kind(q),q.get("arm"),q.get('label'),
                          q['explain'],q['brief'],q['id']])
        result[key]=dict(node=no,raw=raw,proof=proof,read=hit,
            plan={k:n.get(k) for k in sorted(plans) if n.get(k)},
            attrs={k:v for k,v in n.attrib.items() if k not in text_props|plans})
    assert not facts and not targets
    for pos,role,hit,name in inherited:
        assert all(pos)
        peers=[i for i,kind_,words in positions[pos]
               if {role,kind_}=={"dot","call"} and words==hit['words']]
        if not peers and role=="dot":
            # A blank join covers another circle. A hidden target can
            # share the same pixel on a different logical row. Preserve
            # the actual over index. Never turn this into a hit.
            def transforms(num):
                return [m.get('transform') for m in elements if m.get('transform') and nodes[num] in m.iter()]
            def stored(num):
                return [html.unescape(nodes[num].get(k,'')) for k in ('data-tooltip-text','data-tooltip-brief')]
            peers=[i for pt,items in positions.items() if pt[:-1]==pos[:-1] for i,kind_,words in items
                   if kind_=='dot' and words==hit['words']==stored(i) and
                   ((not hit['hit'] and hit['over']==i) or
                    (hit['hit'] and pt==pos and i<hit['target'] and transforms(i)==transforms(hit['target'])))]
            if not peers:
                # Detect the bad transfer between adjacent functions
                # in the old viewer. Keep this as a failure on the new.
                peers=[i for pt,items in positions.items() if pt[:2]==pos[:2] and pt[2:]!=pos[2:]
                       for i,kind_,words in items if kind_=='dot' and words==hit['words']==stored(i)
                       and transforms(i)==transforms(hit['target'])]
                if peers:hit["different binding or row"]=True
        assert len(peers)==1,(name,role,pos,hit,peers)
        hit["from_target"]=peers[0]
    return result

def props(m):return m['attrs'].get("data-rv-kind")
def sections(words):
    return Counter((i,clause)for i,w in enumerate(words)for clause in re.split(r'(?<=\.)\s+|\n+',w))
def difference(x,z):
    """Compare physical properties, displayed words and pointer visibility independently."""
    tags=[]
    if not x or not z:tags.append("mark removed" if x else "mark added")
    else:
        attrs={k for k in x['attrs'].keys()|z['attrs'].keys()if x['attrs'].get(k)!=z['attrs'].get(k)}
        if attrs:
            tags.append('trigger' if attrs=={'class'} and
                [c for c in x['attrs'].get('class','').split()if c not in ('fn-trigger','tooltip-trigger')]==
                [c for c in z['attrs'].get('class','').split()if c not in ('fn-trigger','tooltip-trigger')] else 'attributes')
        if x['plan']!=z['plan']:tags.append('proof references')
        if x['raw']!=z['raw']:tags.append('physical text')
    a,b=(p.get('read',{}) for p in (x,z))
    if a and not b:tags.append('tooltip removed')
    elif b and not a:tags.append('tooltip added')
    if bool(a.get('hit'))!=bool(b.get('hit')):tags.append('lost hit' if a.get('hit') else 'new hit')
    if a and b:
        if a['hit']!=b['hit'] and a['hit'] and b['hit']:tags.append('hit coordinates')
        if a['words']!=b['words']:
            tags.append('sentence order' if sections(a['words'])==sections(b['words']) else 'browser wording')
            if not a['hit'] and not b['hit']:tags.append('hidden')
            if x['raw']==z['raw']:tags.append('composed text')
    return tags

def load(p,t,n):
    d=get(p/t/n)
    h=get(p/('hit-'+t)/n)
    assert hashof(d["timeline_panel"])==h['hash']
    return d,h
def tally(items):
    return ", ".join(f"{w} ×{n}" if n>1 else w for w,n in sorted(items.items()))
def compare(job):
    group,path=job
    f=str(path)[:-2]
    suite=group[:-1] or (path.parts[0] if path.parts[0] in ('book','combos') else 'corpus')
    l,h=load(base,group+old,path)
    r,j=load(B,group+new,path)
    total=Counter(inputs=1,old_targets=len(h["list"]),new_targets=len(j["list"]))
    flags=Counter()
    for prop,name in (("timeline_panel","timeline"),("code_panel","code"),("height","height")):
        if l[prop]!=r[prop]:flags[name]=1
    if h['list']!=j['list']:flags['pointer results']=1
    if not flags:return suite,total,None
    if not set(flags)&{'timeline','code','height'}:flags['viewer only']=1
    left,right=marks(l,h),marks(r,j)
    for idx,side in enumerate((left,right)):
        for k,v in side.items():
            if v['read'].get('different binding or row'):
                flags['different binding or row '+('after' if idx else 'before')]+=1
                assert not idx,(f,k,v['read'])
    removed=Counter()
    added=Counter()
    changed=Counter()
    kinds=Counter()
    accounts=Counter()
    rows=[]
    for k in dict.fromkeys([*left,*right]):
        x=left.get(k,{})
        z=right.get(k,{})
        tags=difference(x,z)
        if not tags:continue
        flags.update(tags)
        if 'mark removed' in tags:removed[str(props(x))]+=1
        elif 'mark added' in tags:added[str(props(z))]+=1
        if set(tags)-{'proof references','hit coordinates'}:
            changed.update([str(props(x or z))])
            for doc in (x,z):
                for _,_,key,*_ in doc.get('proof',[]):kinds[key]+=1
            if x and z:
                p,q=[[(row[0],row[1],row[2]) for row in side['proof']] for side in (x,z)]
                if p!=q:
                    if Counter(p)==Counter(q):accounts['reorder the same compiler occurrences']+=1
                    else:accounts['change which compiler occurrences the mark explains']+=1
                if [row[3:5]for row in x['proof']]!=[row[3:5]for row in z['proof']]:
                    accounts['change path or iteration context']+=1
                if p==q and x['raw']!=z['raw']:accounts['revise the wording for the same occurrences']+=1
                if 'composed text' in tags:accounts['combine the sentences of overlaid targets']+=1
        rows.append(dict(mark=k[0],occurrence=k[1],changes=tags,before=x,after=z))
    if added or removed:accounts['change the physical marks']+=1
    if 'code'in flags:accounts['change the source panel']+=1
    if 'height'in flags:accounts['change panel height']+=1
    if not accounts:
        if 'proof references' in flags:accounts['change proof locations or composition instructions']+=1
        if 'attributes'in flags:accounts['change mark or stroke attributes']+=1
        if not accounts:accounts['other panel or pointer change']+=1
    if not rows:flags['no matched mark edits']=1
    total.update(flags)
    total['changed']=1
    return suite,total,dict(suite=suite,program=f,flags=flags,marks=changed,facts=kinds,added=added,removed=removed,
                       reasons=accounts,details=rows)

if __name__=='__main__':
    jobs=[]
    for p in ('','examples-','generated-'):
        files=[]
        for b,t in ((base,old),(B,new)):
            root=b/(p+t)
            files.append(sorted(n.relative_to(root)for n in root.glob('**/*.rs.z')))
        assert files[0] and files[0]==files[1]
        jobs.extend((p,f)for f in files[0])
    counts=defaultdict(Counter)
    with (B/(dest+'-programs.tsv')).open("w") as summary, \
        gzip.open(B/(dest+'-marks.jsonl.gz'),"wt",compresslevel=3) as out, \
        ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        w=csv.writer(summary,delimiter='\t',lineterminator='\n')
        keys=('flags','reasons','marks','added','removed','facts')
        w.writerow(['suite','program',*keys])
        for suite,c,row in pool.map(compare,jobs,chunksize=3):
            counts[suite].update(c)
            if not row:continue
            w.writerow([suite,row['program'],*[tally(row[t])for t in keys]])
            print(json.dumps(row,ensure_ascii=False,separators=(',',':')),file=out)
    for s in sorted(counts):print(s,dict(sorted(counts[s].items())))
    print("total",sum(counts.values(),Counter()))
