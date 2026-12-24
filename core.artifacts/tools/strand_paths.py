"""Compare each SVG reference path with the union of its pointer paths.
Read the row of each end independently from the line and dot it joins.
Also check agreement with any exact target expressed on a solid piece.
"""
import gzip,json,os,re,sys,math
from pathlib import Path
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import xml.etree.ElementTree as ET

def vertices(path):
    fields=iter(path.split())
    points=[]
    for op in fields:
        if op in ('M','L'):points.append((float(next(fields)),float(next(fields))))
        elif op=='V':points.append((points[-1][0],float(next(fields))))
        else:raise AssertionError(path)
    return points

def within(p,rail):
    for a,b in zip(rail,rail[1:]):
        length=math.dist(a,b)
        if abs(math.dist(p,a)+math.dist(p,b)-length)<1e-6:return True
    return False

def cover(hits,rail):
    if not hits:return 'missing'
    prev=rail[0]
    for _,points in hits:
        if prev!=points[0]:return 'disjoint'
        if any(not within(p,rail) for p in points):return 'off path'
        for a,b in zip(points,points[1:]):
            if a[1]>b[1]:return 'upward'
            if not within(((a[0]+b[0])/2,(a[1]+b[1])/2),rail):return 'shortcut'
        prev=points[-1]
    if prev!=rail[-1]:return 'end'

def inspect(key):
    page=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
    xml=ET.fromstring(page['timeline_panel'])
    # Lines with many transfers reserve extra vertical space. Ask the
    # independently laid out code panel where the source row stands.
    codes=ET.fromstring(page['code_panel'])
    y={int(el.get('data-rv-line')):float(el.get('y'))-5 for el in codes.iter()
       if el.get('data-rv-kind')=='code_line'}
    counts=Counter();examples={};issues=[]
    def note(k,x):
        counts[k]+=1
        examples.setdefault(k,[key,x])
        if k.startswith('error '):issues.append([key,k,x])
    rails=defaultdict(list)
    parts=defaultdict(list)
    silent=set()
    labels=defaultdict(list)
    def state(el):
        i=el.get('data-rv-id')
        claims=page['claims'].get(i,[])
        target=None
        if len(claims)==1 and isinstance(claims[0]['claim'],dict):
            target=claims[0]['claim'].get('IsReference',{}).get('to',{}).get('place')
        return i,int(el.get('data-rv-line')),int(el.get('data-rv-line-end',el.get('data-rv-line'))),target
    checks=page['checks']['marks'];ids=dict(checks['elements'])
    for el in xml.iter():
        kind=el.get('data-rv-kind')
        if el.get('class')in ('mutref','staticref') and el.get('d'):
            rails[el.get('data-hash')].append(vertices(el.get('d')))
        if kind=='bracket':
            i,a,b,target=state(el)
            [hit]=el
            h=hit.get('data-hash')
            path=vertices(hit.get('d'))
            parts[h].append((i,path))
            note('sections',i)
            if not 'pointer-events: stroke' in hit.get('style',''):
                note('raw no hit',i)
                obj=checks['list'][ids[i]]
                [(_,mark)]=obj['reason']['parts']
                [cause]=mark['causes']
                proof=cause['data']['State']
                if isinstance(proof,dict) and 'Inside' in proof and el.get('pointer-events')=='none' and 'pointer-events: none' in hit.get('style','') and not page['claims'][i]:
                    silent.add(i)
                    note('inside-expression',i)
                else:note('error no hit',i)
            if path[0][1]!=y.get(a) or path[-1][1]!=y.get(b):
                note('error row',[i,[a,b],[y.get(a),y.get(b)],path])
            if path[0]==path[-1]:note('zero length',i)
            expected=str(checks['list'][ids[i]]['on']['Column']['hash'])
            if expected!=h:note('error hash',[i,h,expected])
            if target:note('exact target',i)
        if kind in ('line','branch_line'):
            i,a,b,target=state(el)
            h=str(checks['list'][ids[i]]['on']['Column']['hash'])
            if target:labels[h].append((a,b,target))
    for h,pieces in parts.items():
        if h not in rails:note('error no outline',h)
        for i,path in pieces:
            if i in silent:continue
            [sentence]=page['claims'][i]
            c=sentence['claim']
            if not isinstance(c,dict) or 'IsReference' not in c:continue
            target=c['IsReference']['to']['place']
            q=checks['list'][ids[i]]
            a,b=q['rows']
            for left,right,v in labels[h]:
                if left>=b or a>=right:continue
                note('overlap with target',i)
                if v!=target:note('error target',[i,a,b,target,left,right,v])
    for h,outlines in rails.items():
        rest=parts[h][:]
        for rail in outlines:
            note('outlines',[h,rail])
            hits=[]
            while rest:
                hits.append(rest.pop(0))
                if hits[-1][1][-1]==rail[-1]:break
            why=cover(hits,rail)
            if why:note('error '+why,[rail,hits[:8]])
            if len(hits)>1:note('divided',[rail,hits[:8]])
            if hits and not why:
                note('damaged',h)
                if not cover(hits[1:],rail):note('error omitted first undetected',hits)
                offset=[(k,[(x+2,y)for x,y in points]) for k,points in hits]
                if not cover(offset,rail):note('error shift undetected',hits)
        if rest:note('error extra',rest)
    return counts,examples,issues

root=Path(sys.argv[1])
if __name__=='__main__':

    keys=sorted(json.loads((root/'sources.json').read_bytes()))
    total=Counter();programs=Counter();examples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(root/'strand-paths.jsonl').open('w') as out:
        for c,ex,bad in pool.map(inspect,keys,chunksize=5):
            total.update(c);programs.update(c.keys())
            for k,v in ex.items():examples.setdefault(k,v)
            for row in bad:print(json.dumps(row,ensure_ascii=False),file=out)
    stats={k:[v,programs[k]]for k,v in total.items()}
    (root/'strand-paths.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2)+'\n')
    print(root.name,'strand geometry',len(keys),'programs, cases/programs',', '.join(f'{k} {n}/{p}' for k,(n,p)in stats.items()))
