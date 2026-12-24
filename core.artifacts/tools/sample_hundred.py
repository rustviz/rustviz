"""Freeze the second draw before the switch. No judgments in this file.

The sampling unit is one post-switch review record. A program and even
a mark can have multiple records. Retain those multiplicities. No seed
selection, screening, substitution or exclusion based on earlier reviews.
"""
from collections import Counter
import gzip,json,re,sys,random
from pathlib import Path
from xml.etree import ElementTree as ET

SEED=20261225
N=100

def draw(root,out):
    data=[json.loads(x) for x in (root/'instruction-proof.jsonl').open()]
    pop=sorted(x for x in data if x[0]=='review')
    assert len(pop)==json.loads((root/'instruction-proof.json').read_bytes())['cases']['review'][0]
    files=json.loads((root/'sources.json').read_bytes())
    sample=random.Random(SEED).sample(pop,min(N,len(pop)))
    rows=[];doc=['# Questions after switching to the written operations',f'\n{len(sample)} questions drawn without replacement from {len(pop)} review records. Seed {SEED}. The numbers below are in draw order.\n']
    for i,r in enumerate(sample,1):
        _,g,k,mid,kind,form,cause,complaint,proof=r
        p=json.load(gzip.open(root/'pages'/(k+'.json.gz')))
        path=Path(files[k])
        src=path.read_text().splitlines()
        file=path.relative_to(Path.cwd()).as_posix() if path.is_relative_to(Path.cwd()) else 'ref/read-programs/'+path.name
        els=[e for e in ET.fromstring(p['timeline_panel']).iter() if e.get('data-rv-id','').replace(chr(57344),'')==mid]
        text=[e.get('data-tooltip-text')for e in els]
        m=re.search(r'@L(\d+)',mid)
        row=int(m[1]) if m else int(els[0].get('data-rv-line','1')) if els else 1
        shown='\n'.join(f'{n:4}  {s}' for n,s in enumerate(src,1) if row-6<=n<=row+6)
        # No silently discarded questions, including a missing mark.
        rows.append(dict(number=i,source=file,record=r,caption=text,line=row))
        body='\n'.join(t for t in text if t) or '(no caption found)'
        doc.append(f'## {i}. `{file}`\n\n`{mid}`\n\n> {body}\n\nThe judge reported “{complaint}”.\n\n```rust\n{shown}\n```\n')
    out.mkdir(exist_ok=True,parents=True)
    (out/'questions.md').write_text('\n'.join(doc))
    (out/'questions.json').write_text(json.dumps(dict(population=len(pop),seed=SEED,items=rows),ensure_ascii=False,indent=2)+'\n')
    print('sample',len(sample),'of',len(pop),'programs',len({r[2]for r in sample}),'groups',dict(Counter(r[1] for r in sample)))

if __name__=='__main__':draw(*map(Path,sys.argv[1:]))
