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
    counts=Counter()
    actual=Counter()
    examples={}
    def miss(what,why,n=1):
        counts['bad.'+what]+=n
        examples.setdefault(what,why)
    for key,n in expected.items(): counts['wanted.'+key[0]]+=n
    m=data['marks']
    ids=dict(m['elements'])
    groups=defaultdict(list)
    for node in ET.fromstring(page['timeline_panel']).iter():
        if 'data-rv-id' in node.attrib:
            groups[node.get('data-rv-id')].append(node)
    for mid,nodes in groups.items():
        k=nodes[0].get('data-rv-kind')
        if k=='branch_line': k='line'
        if k not in ('arrow','dot','fn','call','line'):continue
        counts['elements.'+k]+=len(nodes)
        if mid not in ids:
            miss('unbound-'+k,mid)
            continue
        if not all(n.get('data-tooltip-text') for n in nodes): miss('no-text-'+k,mid)
        mark=m['list'][ids[mid]]
        parts=mark['reason']['parts']
        if not parts: miss('no-reason-'+k,mid)
        claims=page['claims'].get(mid,[])
        if not claims:miss('silent-'+k,mid)
        if k=='line':
            if len(claims)!=1: miss('states',mid)
            if any('when' in c for c in claims):miss('condition',mid)
            if any((c['claim']=='OtherPathBeside')!=mark['state']['waits'] for c in claims):
                miss('wrong-lane',mid)
        sides=(end(mark['on']),end(mark['to'])) if k in ('arrow','fn') else (end(mark['on']),)
        for body,reason in parts:
            reasons=reason['causes']
            if not reasons: miss('empty-'+k,mid)
            for fact in set(identify(c['fact']) for c in reasons):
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
