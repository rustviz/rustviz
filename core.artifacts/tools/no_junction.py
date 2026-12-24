"""Compare what actually reached the SVG before and after removing junction dots."""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import xml.etree.ElementTree as ET
import gzip, json, os, sys

def picture(path,counts,tag):
    page=json.load(gzip.open(path))
    m=page['checks']['marks']
    ids=dict(m['elements'])
    data=Counter()
    shapes={}
    for node in ET.fromstring(page['timeline_panel']).iter():
        mid=node.get('data-rv-id')
        if not mid:continue
        kind=node.get('data-rv-kind')
        mark=m['list'][ids[mid]]
        claims=page['claims'].get(mid,[])
        words=node.get('data-tooltip-text','')
        proof=[c for _,p in mark['reason']['parts'] for c in p['causes']]
        if kind=='dot' and len(proof)==1 and 'Junction' in proof[0]['data']:
            assert not words and not claims
            counts[tag+' geometric']+=1
            counts[tag+' geometric '+proof[0]['fact']['Junction']['change']]+=1
            continue
        if kind=='dot' and not (proof and claims and words.strip()):
            counts[tag+' missing text or event']+=1
        counts[tag+' '+kind]+=1
        # Compare the column, row, every contributing operand, state, arrow
        # endpoints, typed claims and printed words. IDs can be renumbered.
        data[kind,json.dumps([mark,claims,words],sort_keys=True,separators=(',',':'))]+=1
        if kind in ('line','branch_line'):
            lines=tuple(p.get('points') for p in node if p.get('points'))
            assert lines and mid not in shapes
            shapes[mid]=lines
    return data,shapes

def shape(lines):
    return [[tuple(map(float,z.split(','))) for z in l.split()] for l in lines]

def bends(lines):
    return tuple(tuple(round(x1-x0,3) for (x0,_),(x1,_) in zip(l,l[1:])) for l in lines)

def compare(paths):
    counts=Counter()
    (old,a),(new,b)=(picture(p,counts,t) for p,t in zip(paths,['before','after']))
    delta=[]
    for mid in sorted(a.keys()|b.keys()):
        if a.get(mid)==b.get(mid):continue
        counts['changed stroke']+=1
        if mid not in a or mid not in b:
            counts['changed stroke id']+=1
        else:
            before,after=shape(a[mid]),shape(b[mid])
            if bends(before)!=bends(after):
                counts['changed bends']+=1
            else:
                shifts={(round(x1-x0,3),round(y1-y0,3)) for l,r in zip(before,after)
                        for (x0,y0),(x1,y1) in zip(l,r)}
                counts['translated' if len(shifts)==1 else 'resized']+=1
        if len(delta)<2:delta.append([mid,a.get(mid),b.get(mid)])
    for tag,collection in [('lost',old-new),('new',new-old)]:
        for (kind,x),n in collection.items():
            counts[tag+' '+kind]+=n
            if len(delta)<3:delta.append((tag,kind,x[:240]))
    return paths[0].name[:-8],counts,delta

if __name__=='__main__':
    a,b=(sorted((Path(x)/'pages').glob('*.json.gz')) for x in sys.argv[1:3])
    assert a and [x.name for x in a]==[x.name for x in b]
    total=Counter()
    files=Counter()
    examples={}
    changed=0
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for key,n,d in pool.map(compare,zip(a,b),chunksize=5):
            total.update(n)
            files.update(n.keys())
            if d:changed+=1
            if d and len(examples)<12:examples[key]=d
    result={'files':len(a),'counts':total,'programs':files,'examples':examples}
    print('SVG difference',len(a),'programs,',changed,'with changed event, claim or stroke',dict(total))
    Path(sys.argv[3]).write_text(json.dumps(result,indent=2,sort_keys=True)+'\n')
