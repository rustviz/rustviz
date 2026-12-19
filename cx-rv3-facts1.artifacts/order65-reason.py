"""Print exact compiler and raw SVG context for joined-order candidates."""
from read import *
import xml.etree.ElementTree as et
import collections,json,os,sys
base=Path(os.environ['B'])
tag=sys.argv[1]
seen=set()
for x in map(json.loads,open(base/('overlay65-'+tag+'.jsonl'))):
    key=x['file'],x['marks'][0]
    if key in seen:continue
    seen.add(key)
    for suite in ('','generated-','examples-'):
        f=base/(suite+tag)/(x['file']+'.z')
        if f.exists():break
    doc=get(f)
    nodes=list(et.fromstring(doc["timeline_panel"]).iter())
    pair=[]
    for mark in x['marks']:
        m,=[n for n in nodes if n.get("data-rv-id")==mark]
        r=[q for q in doc["audit"]["records"]if q['mark']==mark]
        pair.append(dict(attr=m.attrib,rec=[dict(fact=q['fact']['kind'],loan=q['fact'].get('loan',{}).get('issue'),arm=q['arm'],cue=q['cue'],witness=q['witness'],words=q['explain'],body=q['body'])for q in r]))
    print(json.dumps(dict(program=x['file'],marks=x['marks'],pair=pair,words=x['words']),ensure_ascii=False))
