"""Freeze three samples before the new reading.

For disputed statements the unit remains the review record, as in the
previous 100. For undisputed statements use a sentence at a specific mark
whose original checks all agree and which has no outstanding objection in
the new review. Undecided rows, including unread claims, are ineligible
for the confirmed sample. The third population is every undecided
question, including unread claims and repeated questions on a mark. A mark or file can occur more than once. No
example is removed because it was present in an earlier round.
"""
import argparse,gzip,json,random,re
from collections import defaultdict
from pathlib import Path
from xml.etree import ElementTree as ET

SEEDS={'disputed':20261226,'undisputed':20261227,'undecided':20261228}
SIZES={'disputed':100,'undisputed':50,'undecided':30}

def survey(root,review):
    veto=set()
    for line in review.open():
        data=json.loads(line)
        if data[0]=='review':
            veto.add((data[2],data[3]))
            yield 'disputed',data
    for f in sorted((root/'truth-programs').glob('*.json.gz')):
        k=f.name[:-8]
        decisions=defaultdict(list)
        for i,row in enumerate(json.load(gzip.open(f))['rows']):
            mid,sentence,kind,form,verdict,why,way,cause=row
            if verdict=='undecided':
                yield 'undecided',['undecided',kind,k,mid,kind,form,cause or '',sentence or '',[i,why,way]]
            if sentence:decisions[mid,sentence].append((kind,form,verdict))
        for (mid,s),values in decisions.items():
            if (k,mid)not in veto and all(v[2]=='confirmed'for v in values):
                kind,form,_=values[0]
                yield 'undisputed',['confirmed','all confirmed',k,mid,kind,form,None,s,values]

def present(root,out,group,rows):
    n=len(rows)
    seed=SEEDS[group]
    selected=random.Random(seed).sample(sorted(rows),SIZES[group])
    data=dict(seed=seed,population=n,items=[])
    files=json.loads((root/'sources.json').read_bytes())
    doc=[f'# The {group} statements', '',f'{len(selected)} out of {n:,}, seed {seed}.','']
    for j,item in enumerate(selected,1):
        tag,g,key,mid,kind,form,cause,why,details=item
        path=Path(files[key])
        src=path.read_text().splitlines()
        rel=path.relative_to(Path.cwd()).as_posix() if path.is_relative_to(Path.cwd())else 'ref/read-programs/'+path.name
        d=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
        els=[x for x in ET.fromstring(d['timeline_panel']).iter() if x.get('data-rv-id','').replace(chr(57344),'')==mid]
        caption=[x.get('data-tooltip-text')for x in els]
        match=re.search(r'@L(\d+)',mid)
        line=int(match[1]) if match else int(els[0].get('data-rv-line','1')) if els else 1
        data['items'].append(dict(number=j,source=rel,record=item,caption=caption,line=line))
        doc.extend([f'## {j}. `{rel}`','',f'`{mid}`','',
                    '> '+('\n'.join(x for x in caption if x)or'(no caption found)'),'',
                    ('The judge reported ' if tag=='review' else 'The statement is ')+f'“{why}”.','',
                    '```rust'])
        doc.extend(f'{i:4}  {s}'.rstrip()for i,s in enumerate(src,1)if line-6<=i<=line+6)
        doc.extend(['```',''])
    dest=out/group
    dest.mkdir(exist_ok=True,parents=True)
    (dest/'questions.json').write_text(json.dumps(data,ensure_ascii=False,indent=2)+'\n')
    (dest/'questions.md').write_text('\n'.join(doc))
    print(group,seed,len(selected),'out of',n,'programs',len({r[2]for r in selected}))

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__)
    for k in ['root','review','out']:p.add_argument(k,type=Path)
    a=p.parse_args()
    pop=defaultdict(list)
    for group,record in survey(a.root,a.review):pop[group].append(record)
    if (a.root/'truth-all.json').exists():
        totals=json.loads((a.root/'truth-all.json').read_text())['questions_programs']
        assert len(pop['undecided'])==totals['undecided'][0]
    for group in SIZES:present(a.root,a.out,group,pop[group])
