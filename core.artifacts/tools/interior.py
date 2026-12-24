"""Damage one interior per file, keeping the independent HIR witness.

A blank caption must fail for an ordinary line. For a genuinely silent
line, supplying a statement, a tooltip or pointer activity must fail.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import json,gzip,os,sys
from pathlib import Path
import xml.etree.ElementTree as ET
sys.path.insert(0,str(Path(__file__).parent))
import svg_audit

def inspect(p):
    name,status,stats=p
    counts=Counter()
    n=stats.get('line.no-claim',0)+stats.get('branch_line.no-claim',0)
    if not n:return counts
    counts['blank pieces']=n
    file=root/'pages'/(name+'.json.gz')
    doc=json.loads(gzip.decompress(file.read_bytes()))
    m=doc['checks']['marks']
    bodies={w['body']:w for w in doc['checks']['witnesses']}
    found=Counter()
    mid=None
    xml=ET.fromstring(doc['timeline_panel'])
    ids=dict(m['elements'])
    for node in xml.iter():
        if node.get('data-rv-kind') not in ('line','branch_line'):continue
        key=node.get('data-rv-id')
        ix=ids[key]
        obj=m['list'][ix]
        if 'Line' not in obj['kind'] or doc['claims'][key]:continue
        [(body,part)]=obj['reason']['parts']
        [cause]=part['causes']
        a,b=(cause['data']['State']['Inside'][k] for k in ('above','below'))
        assert a<=b
        found['positive span' if b>a else 'point']+=1
        assert not any(a<int(r)<=b for r in bodies[body]['insertions'])
        assert not any(a<r<=b for r in bodies[body]['gaps'])
        if mid is None and b>a:mid,table,row=key,bodies[body]['insertions'],b
    assert sum(found.values())==n
    counts.update(found)
    if mid is None:return counts
    def detect(k):
        counts[k+' trials']+=1
        if 'bad.'+k not in svg_audit.audit(doc)[0]:counts[k+' missed']+=1
    table[str(row)]=0
    detect('silent-over-statement')
    table.pop(str(row))
    doc['claims'][mid]=[{'claim':{'Holds':{}}}]
    detect('silent-state')
    doc['claims'][mid]=[]
    node=next(x for x in xml.iter() if x.get('data-rv-id')==mid)
    node.set('pointer-events','all')
    doc['timeline_panel']=ET.tostring(xml,encoding='unicode')
    detect('silent-hover')
    old=next((k for k,ix in m['elements'] if 'Line' in m['list'][ix]['kind'] and doc['claims'][k]),None)
    if old:
        doc['claims'][old]=[]
        detect('silent-line')
    return counts

root=Path(sys.argv[1])
if __name__=='__main__':
    totals=Counter();programs=Counter()
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for c in pool.map(inspect,map(json.loads,(root/'files.jsonl').read_text().splitlines()),chunksize=8):
            totals.update(c);programs.update(c.keys())
    report={k:[v,programs[k]] for k,v in totals.items()}
    (root/'inside.json').write_text(json.dumps(report,sort_keys=True,indent=2)+'\n')
    print(root.name,'interior checks cases/programs',', '.join(f'{k} {n}/{p}'for k,(n,p)in report.items()),
        'missed',sum(v for k,v in totals.items() if k.endswith('missed')))
