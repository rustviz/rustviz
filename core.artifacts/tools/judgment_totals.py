"""Keep undecided, confirmed and all four review counts visible together."""
from pathlib import Path
import json, os, re
base=Path(os.environ['RUNDIR'])
area=Path(__file__).resolve().parents[1]/'round4'

def read(folder,name):
    return json.loads((folder/(name+'.json')).read_text())

def show(numbers):
    return '/'.join(map(str,numbers))

steps={read(p.parent,'results')['after']:p.parent.name for p in sorted(area.glob('*/results.json'))}
steps['written2']='first'
steps=sorted(steps,key=lambda n:(int(re.search(r'[0-9]+',n)[0]),n))
head=['# Outcomes for every product round','',
      'Each cell gives questions / programs. A file can occur in several columns. Confirmed and undecided come from the supplied judge before the independent proofs. These counts have different denominators from the sampled sentences. Review is what remains of raw contradictions after the ten frozen and six repaired checks. The independent proofs do not convert undecided rows into confirmations.','',
      'Each run drew 4,706 programs. The combined judge could not compile `type_names_itself`. The full classification by form is in [the data](outcomes.json).','']
totals={}
for name in steps:
    root=base/name
    raw=read(root,'truth-all')
    questions=raw['questions_programs']
    review=read(root,'review6')
    undecided={k:v['undecided']for k,v in raw['groups'].items()if 'undecided'in v}
    types={k:v['undecided']for k,v in raw['forms'].items()if 'undecided'in v}
    assert sum(n for n,p in undecided.values())==sum(n for n,p in types.values())==questions['undecided'][0]
    assert review['raw']==questions['contradicted']
    totals[name]=dict(review=review['cases']['review'],undecided=questions['undecided'],
                      confirmed=questions['confirmed'],raw=review['raw'],matched=review['matched'],
                      frozen=review['frozen'],groups=undecided,forms=types)
groups=sorted({g for t in totals.values()for g in t['groups']})
for field,cols in [(None,['review','undecided','confirmed','raw','matched','frozen']),('groups',groups)]:
    if field:head+=['','## Undecided by kind','']
    head+=['| Run | '+' | '.join(cols)+' |','|---|'+'---:|'*len(cols)]
    for name,item in totals.items():
        if field:item=item[field]
        head+=['| '+name+' | '+' | '.join(show(item.get(k,[0,0]))for k in cols)+' |']
head.append('')
(area/'outcomes.md').write_text('\n'.join(head))
(area/'outcomes.json').write_text(json.dumps(totals,indent=1,ensure_ascii=False)+'\n')
name=steps[-1]
print(name,'review, undecided and confirmed with programs',*(show(totals[name][k])for k in ('review','undecided','confirmed')),
      'undecided by kind',totals[name]['groups'])
