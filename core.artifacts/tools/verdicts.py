"""Tabulate the independent handwritten judgments with their compiler records."""
import json,re,sys
from collections import Counter,defaultdict
from pathlib import Path
out=Path(sys.argv[1])
def read(k):return json.loads((out/(k+'.json')).read_bytes())
q=read('questions')
v=read('verdicts')
edits=read('copies')
copies=read('probes')
proof=read('evidence')
ids=[i['number'] for i in q['items']]
assert ids==list(range(1,len(v)+1))==[i['index']for i in proof]
assert set(map(int,edits))==set(ids)==set(map(int,v))
assert [(i,c)for i,c,e in copies]==[(i,c)for i in ids for c in [None,*edits[str(i)]]]
probes=Counter('control' if not c else 'failed' if e else 'passed'for i,c,e in copies)
assert probes['control']==len(v)and all(not e for i,c,e in copies if not c)
counts=Counter()
by=defaultdict(Counter)
programs=set()
notes=[]
for item,e in zip(q['items'],proof):
    n=item['number']
    vote,why,review=v[str(n)]
    issue=item['record'][1]
    assert item['record'][3]==e['mark']and e['sentences'] and review
    counts[vote]+=1;by[issue][vote]+=1;programs.add(item['source'])
    source=item['source']
    pos=f"{Path(source).stem} L{item['line']}"
    link=f"[{pos}](../../../{source}#L{item['line']})" if Path(source).is_file() else pos+' (reader program)'
    trial=[]
    for i,change,err in copies:
        if i!=n or not change:continue
        refused=', '.join(dict.fromkeys(t[0]or'syntax'for t in err))
        trial.append(f"L{change[0]} {refused or 'accepted'}")
    text=' '.join(e['sentences'])
    notes.extend([f'### {n}. {vote} · {link}','',f'> {text}','','The judge reported “'+e['complaint']+'”.',
                  '',review,'',' · '.join(trial),''])
assert set(counts)<={'Both','Judge','Page'}
k=counts['Both']+counts['Page']
estimate=q['population']*k/len(v)
intro=[f'# The hundred judgments on the written operations',
       '',f"**{k} of the {len(v)} disputed claims mislead on the page.** I found {counts['Page']} faults on the page alone, {counts['Judge']} in the judgment alone and {counts['Both']} on both sides. Applied to the {q['population']:,} review records that is **{estimate:,.2f}** estimated page faults. The agreed point estimate is {'below' if estimate<=1350 else 'above'} the 1,350 mark. This is an estimate for the disputed records only. It does not measure claims the judge missed.",'',
       f"The [questions](questions.md) were sent separately. The [draw](questions.json) used seed {q['seed']}, committed before the switch. It includes {len(programs)} distinct programs. The unit is one disputed statement, so a mark may contain further text. I checked the disputed statement in the full caption and counted misleading timing or subject as a fault even where an underlying MIR operation exists. A correct claim can disagree with an inserted use on a different arm, body or side of the same operation.",'',
       f"All {probes['control']} controls compiled. Of {probes['failed']+probes['passed']} independent copies rustc accepted {probes['passed']} and refused {probes['failed']}. [The edits](copies.json) are a prefix at a line or a substitution on a line. [The answers](probes.json) record later errors as well. Multiple errors can be due to the same inserted move. For example, removing a value can interfere with a later use while being legal at the insertion. An added use can extend a loan. The [unchanged MIR](mir.json.gz) and [marks and causes](evidence.json) establish the original dataflow and drops. No examples ran.",'',
       '## By decision','','| Decision | Page | Judge | Both | Total |','|---|---:|---:|---:|---:|']
for group,d in sorted(by.items(),key=lambda x:(-x[1].total(),x[0])):
    intro.append(f"| {group.capitalize()} | {d['Page']} | {d['Judge']} | {d['Both']} | {d.total()} |")
intro.extend(['','## Decisions',''])
(out/'README.md').write_text('\n'.join(intro+notes))
print(len(programs),'programs',dict(counts),'page rate',k/len(v),'estimate',estimate,dict(probes))
