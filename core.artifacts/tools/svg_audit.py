"""Check the displayed SVG, using expected endpoints from before layout.

A ledger check alone cannot detect an arrow the SVG code forgot to draw.
Count occurrences, including equal labels, repeated operands and shadowed
columns. Function calls used only for a borrow have the f on the dot.
"""
import argparse
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip
import json
import os
from pathlib import Path
import xml.etree.ElementTree as ET


def identify(x):
    return json.dumps(x,sort_keys=True,separators=(',',':'))


def end(j):
    if isinstance(j, dict) and 'Column' in j and isinstance(j['Column'], dict):
        return identify({'Column':j['Column']['hash']})
    return identify(j)


def events(picture):
    expected=Counter()
    for body,columns,transfers in picture:
        for col,dots,lines in columns:
            h=identify({'Column':col})
            for inputs in dots:
                for fact in set(map(identify,inputs)):
                    expected['dot',body,h,fact]+=1
            for fact in lines: expected['line',body,h,identify(fact)]+=1
        for left,right,how,inputs in transfers:
            takes=isinstance(right,dict) and 'Function' in right
            gives=isinstance(left,dict) and 'Function' in left
            only_borrows=isinstance(how,dict) and 'Lend' in how and takes
            for fact in set(map(identify,inputs)):
                if only_borrows:
                    expected['call',body,end(left),fact]+=1
                else:
                    expected['arrow',body,end(left),end(right),fact]+=1
                    if takes or gives:
                        expected['fn',body,end(left),end(right),fact]+=1
    return expected


def audit(page):
    data=page['checks']
    expected=events(data['picture'])
    for body,col,ident,points in data.get('strands',[]):
        expected['bracket',body,identify({'Column':col}),identify(ident)]+=1
        assert points
    counts=Counter()
    actual=Counter()
    examples={}
    def miss(what,why,n=1):
        counts['bad.'+what]+=n
        examples.setdefault(what,why)
    for key,n in expected.items(): counts['wanted.'+key[0]]+=n
    m=data['marks']
    ids=dict(m['elements'])
    insertions={w['body']:set(w['gaps'])|set(map(int,w['insertions'])) for w in data['witnesses'] if 'gaps' in w}
    locations={b['body']:b['locations'] for b in data['witnesses']}
    # A guard restriction starts with a real MIR FakeBorrow, on
    # exactly the projected place that the printed text names.
    protected={(b['body'],tuple(e['at']),identify(e['place']))
               for b in data['rustc'] for e in b['events'] if e['k']=='FakeLoan'}
    groups=defaultdict(list)
    for node in ET.fromstring(page['timeline_panel']).iter():
        if 'data-rv-id' in node.attrib:
            groups[node.get('data-rv-id')].append(node)
    for mid,nodes in groups.items():
        k=nodes[0].get('data-rv-kind')
        if k=='branch_line': k='line'
        if k=='bracket' and 'strands' not in data:continue
        if k not in ('arrow','dot','fn','call','line','bracket'):continue
        counts['elements.'+k]+=len(nodes)
        if mid not in ids:
            miss('unbound-'+k,mid)
            continue
        mark=m['list'][ids[mid]]
        parts=mark['reason']['parts']
        if not parts: miss('no-reason-'+k,mid)
        claims=page['claims'].get(mid,[])
        missing=not all(n.get('data-tooltip-text') for n in nodes)
        if missing:counts['raw.no-text-'+k]+=1
        if not claims:counts['raw.silent-'+k]+=1
        inside=None
        if k=='line':
            if len(claims)!=1:counts['raw.states']+=1
            if len(parts)==1 and parts[0][1]['causes']:
                body,part=parts[0]
                a,b=mark['rows']
                cursor=a
                for cause in part['causes']:
                    state=cause['data'].get('State')
                    if state is None or 'Line' not in cause['fact']:miss('untyped-state',mid)
                    elif isinstance(state,dict):inside=state.get('Inside')
                    # Exactly one state on the entire stretch. Even two
                    # identical slots must justify their separate rows.
                    x,y=cause.get('interval',(a,b))
                    if (x!=cursor or y<=x or y>b or
                            cause['data']!=part['causes'][0]['data']):
                        miss('state-identity',mid)
                    cursor=y
                if cursor!=b:miss('state-identity',mid)
            else:miss('state-identity',mid)
        if k=='bracket':
            if len(claims)!=1:counts['raw.bracket-count']+=1
            if len(parts)!=1 or len(parts[0][1]['causes'])!=1:miss('bracket-proof',mid)
            else:
                body,part=parts[0]
                reason=part['causes'][0]
                if 'Strand' not in reason['fact'] or 'State' not in reason['data']:miss('bracket-identity',mid)
                else:
                    state=reason['data']['State']
                    if isinstance(state,dict):inside=state.get('Inside')
                    if inside:
                        if any(inside[k]!=reason['fact']['Strand'][k] for k in ('above','below')):miss('bracket-span',mid)
                        if any('pointer-events: none' not in child.get('style','') for n in nodes for child in n):
                            miss('bracket-pointer',mid)
        if k=='dot':
            # Look at the actual visible glyphs, including former silent
            # geometry. Each needs a printed claim and an event witness.
            if missing:miss('dot-without-tooltip',mid)
            if not claims:miss('dot-without-claim',mid)
            def real(body,r):
                f,d=r['fact'],r['data']
                if 'Event' in d:return True
                if 'State' not in d:return False
                if 'Entry' in f:return True
                if 'Access' not in f or not isinstance(d['State'],dict):return False
                here=d['State'].get('Here',{})
                if 'Empty' in here:return True
                if 'Guard' not in here:return False
                at=f['Access']['at']
                what=here['Guard']['what']
                if at!=r['at'] or at>=len(locations[body]):return False
                evidence=body,tuple(locations[body][at]),identify(what.get('place'))
                if evidence not in protected:return False
                counts['verified.guard-start']+=1
                for s in claims:
                    if s['claim']==here:return True
                    # Two distinct constant indices of a guarded slice
                    # have the same written description. Require the
                    # exact second projection *and* the matching printed
                    # guard on the same mark. Neither alone suffices.
                    if here in s.get('also',[]):
                        first=s['claim'].get('Guard') if isinstance(s['claim'],dict) else None
                        if not first or first['what']['text']!=what['text']:continue
                        if first['what']['place']==what['place']:continue
                        counts['verified.guard-companion']+=1
                        return True
                return False
            if any(not part['causes'] or not all(real(b,r) for r in part['causes']) for b,part in parts):
                miss('non-event-dot',mid)
        junction=None
        if k=='dot' and len(parts)==1 and len(parts[0][1]['causes'])==1:
            cause=parts[0][1]['causes'][0]
            key=cause['fact'].get('Junction')
            junction=cause['data'].get('Junction')
            if key is not None or junction is not None:
                if key is None or junction is None:
                    miss('untyped-junction',mid)
                else:
                    counts['junctions']+=1
                    miss('junction-dot',mid)
                    a,b=junction['incoming'],junction['outgoing']
                    valid={'Start':a==0 and b>=1, 'End':a>=1 and b==0,
                           'State':a==b==1, 'Join':a>=2 and b>=1, 'Fork':a==1 and b>=2}
                    if not valid[key['change']]:miss('wrong-junction',mid)
                    if claims:miss('junction-state',mid)
        if inside is not None:
            a,b=inside['above'],inside['below']
            counts['inside-expression' if k=='line' else 'inside-strand']+=1
            if b<a or body not in insertions or any(a<r<=b for r in insertions[body]):miss('silent-over-statement',mid)
            if claims or mark['state']['waits']:miss('silent-state',mid)
        if inside is not None or junction is not None:
            if any(n.get('data-tooltip-text') or 'tooltip-trigger' in n.get('class','') or
                   n.get('pointer-events')!='none' or any('pointer-events: stroke' in child.get('style','')
                   for child in n.iter()) for n in nodes):miss('silent-hover',mid)
        else:
            if missing:miss('no-text-'+k,mid)
            if not claims:miss('silent-'+k,mid)
            if k=='line' and len(claims)!=1:miss('states',mid)
            if k=='bracket' and len(claims)!=1:miss('bracket-count',mid)
        if k in ('line','bracket'):
            if any('when' in c for c in claims):miss('condition',mid)
            if any((c['claim']=='OtherPathBeside')!=mark['state']['waits'] for c in claims):
                miss('wrong-lane',mid)
        sides=(end(mark['on']),end(mark['to'])) if k in ('arrow','fn') else (end(mark['on']),)
        for body,reason in parts:
            reasons=reason['causes']
            if not reasons: miss('empty-'+k,mid)
            # The expected line inventory above counts occurrences,
            # including adjacent uses of the *same* MIR location.
            facts=[identify(c['fact']) for c in reasons]
            for fact in (facts if k=='line' else set(facts)):
                actual[(k,body,*sides,fact)]+=1
    for delta,kind in ((expected-actual,'lost-'),(actual-expected,'extra-')):
        for key,n in delta.items():
            miss(kind+key[0],key,n)
    return counts,examples


def one(path):
    with gzip.open(path) as f:page=json.load(f)
    counts,examples=audit(page)
    return path.name[:-8],counts,examples


if __name__=='__main__':
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument('folder',type=Path)
    d=args.parse_args().folder
    totals=Counter()
    examples={}
    programs=Counter()
    files=sorted((d/'pages').glob('*.json.gz'))
    with (d/'svg.jsonl').open('w') as log, ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for name,counts,why in pool.map(one,files,chunksize=8):
            totals.update(counts)
            for k,x in why.items():
                programs[k]+=1
                examples.setdefault(k,[name,x])
            if why:print(json.dumps([name,counts,why]),file=log)
    result=dict(files=len(files),counts=totals,programs=programs,examples=examples)
    (d/'svg.json').write_text(json.dumps(result,sort_keys=True,indent=2)+'\n')
    print(d.name,'SVGs',len(files),len(programs),'issue groups (cases/programs)',
          ', '.join(f"{k} {totals['bad.'+k]}/{programs[k]}" for k in sorted(programs)))
