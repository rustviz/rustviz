"""Compare the agreed prediction, without changing its names or groups."""
from pathlib import Path
import json,sys
first,last,out=map(Path,sys.argv[1:4])
prediction=out/'prediction.md'
expected={}
for line in prediction.read_text().splitlines():
    if not line.startswith('| ') or line.startswith(('| Decision','| **')):continue
    name,a,b,c,_=map(str.strip,line.strip('|').split('|'))
    expected[name.lower()]=[int(n.replace(',',''))for n in [a,b,c]]

def read(root):
    cases=json.loads((root/'instruction-proof.json').read_bytes())['cases']
    matched=json.loads((root/'accounted.json').read_bytes())['cases']
    truth=json.loads((root/'truth-all.json').read_bytes())['questions_programs']
    assert cases['all']==matched['all']==truth['contradicted']
    return dict(**truth,matched=matched['review'],review=cases['review'],**{k:v for k,v in cases.items()if ' 'in k})
a,b=read(first),read(last)
assert len(expected)==16
assert set(expected)=={k[7:]for k in a if k.startswith('review ')}
assert sum(n for n,_,_ in expected.values())==5180
assert sum(n for _,_,n in expected.values())==2927
fmt=lambda pair: f'{pair[0]:,} / {pair[1]:,}'
lines=['# Written operations and the frozen strict check','',
       'Each count is claims / programs. One program can have several kinds of disagreement. '
       'The ten instruction proofs and the translator are unchanged. Each row keeps its original group.','',
       '| Disposition | Before | After | Change in claims |','|---|---:|---:|---:|']
for k in ['confirmed','contradicted','undecided','matched','review']:
    lines.append(f'| {k.capitalize()} | {fmt(a[k])} | {fmt(b[k])} | {b[k][0]-a[k][0]:+,} |')
lines+=['','## Forecast and result','',
        'The [forecast](prediction.md) was committed before the table was built. A positive change means more questions. '
        'The last column compares the result to the predicted remainder.','',
        '| Group | Before | Forecast | After | Change | Above forecast |','|---|---:|---:|---:|---:|---:|']
names=list(expected)+sorted({k[7:]for k in b if k.startswith('review ')}-set(expected))
for n in names+['total']:
    key='review '+n if n!='total'else'review'
    base,_,guess=expected.get(n,[5180,2253,2927] if n=='total'else [0,0,0])
    old=a.get(key,[0,0])
    new=b.get(key,[0,0])
    assert base==old[0],n
    lines.append(f'| {n.capitalize()} | {fmt(old)} | {guess:,} | {fmt(new)} | {new[0]-base:+,} | {new[0]-guess:+,} |')
lines+=['',f'The original mark was 2,590. The difference is {b["review"][0]-2590:+,}. '
        'The deciding mark uses the separate random sample.','',
        '## Claims resolved by evidence about the measurement','',
        '| Proof | Before | After | Change |','|---|---:|---:|---:|']
for k in sorted(set(a)|set(b)):
    if not k.startswith('measurement '):continue
    old=a.get(k,[0,0])
    new=b.get(k,[0,0])
    lines.append(f'| {k[12:].capitalize()} | {fmt(old)} | {fmt(new)} | {new[0]-old[0]:+,} |')
(out/'forecast.md').write_text('\n'.join(lines)+'\n')
print('\n'.join(lines[4:36]))
