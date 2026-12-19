"""Attach prior human judgments only to the exact reviewed sample.
Every row carries the unabridged pair of strings, exact source lines
and specific independently compiled instructions. If any change, the
old judgments cannot be used without further review.
"""
import csv,hashlib,json,sys,runpy
from pathlib import Path
from nll65 import B,source
A=Path(__file__).parent
M=runpy.run_path(str(A/"order67-mir.py"))
tag,base=sys.argv[1:3]
records=list(map(json.loads,open(B/(base+'-sample-mir.jsonl'))))
probes={r['id']:r['probe']for r in map(json.loads,open(B/(base+'-probes.jsonl')))}
assert set(probes)=={3,24,27,30}
loans={2:(None,4,'bb1[3..=4]'),4:(0,2,'bb1[4..=6]'),16:(9,32,'bb31[4..=5]'),
       19:(2,7,'bb4[5..=7]'),30:(6,39,'bb15[9..=10]'),31:(12,25,'bb18[6..=14], bb19[0..=12], bb20[0..=4]')}
notes=(A/'release-review.txt').read_text().splitlines()
table=[]
for r,line in zip(records,notes,strict=True):
    n,lines,locations,decision=line.split('|')
    i=r['id']
    assert int(n)==i
    text=source(r['file']).read_text().splitlines()
    rows=['L'+k+' '+text[int(k)-1].strip() for k in lines.split()]
    citations=[]
    for loc in locations.split():
        *body,bb,j=loc.split('.')
        if body:owner,=body
        else:owner,=r['body']
        point='bb'+bb+'['+j+']'
        section=r['body'][owner]
        instruction=section['code'][point].replace(str(source(r['file']).resolve()),r['file'])
        citations.append('b'+owner+' '+point+' '+instruction)
    if i in loans:
        bw,reg,expected=loans[i]
        f=M['fetch'](dict(file=r['file'],body=int(owner)),tag)[1]
        if bw is not None:assert f.loans[bw][1]==reg
        assert f.values[reg]==expected
        citations.append(f"'?{reg} = {expected}")
    if i in probes:
        for k,q in probes[i].items():
            if k=='closure':citations.append(q)
            elif q['exit']:citations.append(q['diagnostic'].splitlines()[0])
            else:citations.append('rustc accepted '+k)
    table.append([n,r['file'],r['target'],r['mark'],*r['words'],' / '.join(rows),' / '.join(citations),decision])
signature=hashlib.sha256(json.dumps(table,ensure_ascii=False).encode()).hexdigest()
reference=(A/"release-review.sha").read_text().strip()
print(len(table),'selected targets',signature,flush=True)
if signature!=reference:
    raise ValueError('Review signatures differ. Recheck the table against this render.')
with open(B/(base+'-judgments.tsv'),'w')as out:
    w=csv.writer(out,delimiter='\t',lineterminator='\n')
    w.writerow(['draw','file','target','mark','Explain','Brief','source','rustc','assessment'])
    w.writerows(table)
print('Matched the reviewed sample',len(table))
