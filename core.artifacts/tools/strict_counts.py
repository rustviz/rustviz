"""Keep the denominators, the judge's causes and the programs affected.

Do not reproduce the gate's forgiveness for "to look at" verdicts.
"""
import argparse
from collections import defaultdict,Counter
import json
from pathlib import Path
import re
p=argparse.ArgumentParser(description=__doc__)
p.add_argument("file",type=Path)
a=p.parse_args()
d=a.file
changes=d.name.startswith('blind-')
def breakdown(rows):
    return {k:[len(v),len(set(v))] for k,v in sorted(rows.items())}
def collect():
    groups=defaultdict(lambda:defaultdict(list))
    kinds=defaultdict(lambda:defaultdict(list))
    totals=defaultdict(list)
    examples={}
    by_cause=defaultdict(list)
    unread=defaultdict(list)
    with d.open() as f:
        head=f.readline().strip().split('\t')
        # TSV output writes raw source expressions into some cells.
        def entries():
            pending=''
            for line in f:
                if re.match(r'^[^\t]+\t[^\t]+\t(?:(?:confirmed|contradicted|undecided)\t|\w+\t\w+\t(?:confirmed|contradicted|undecided)\t)',line):
                    if pending: yield pending.strip('\n')
                    pending=line
                else: pending+=line
            if pending:yield pending.strip('\n')
        for line in entries():
            r=dict(zip(head,line.split('\t',len(head)-1),strict=True))
            verdict,program=r['verdict'],r['program']
            totals[verdict].append(program)
            form=r['part'] if changes else r['kind']+'/'+r['form']
            group=r['claim'] if changes else r['kind']
            groups[group][verdict].append(program)
            kinds[form][verdict].append(program)
            if group=='unread': unread[form].append(program)
            if verdict==('contradicted' if not changes else 'confirmed') or changes and verdict=='undecided':
                how=form+'/'+verdict if changes else r['cause'] or form
                by_cause[how].append(program)
                examples.setdefault(how,r)
    count=breakdown(totals)
    counts=breakdown(by_cause)
    print(d.parent.name,d.stem,count,"unread",breakdown(unread),len(counts),'groups (cases/programs)',', '.join(f'{k} {n}/{p}' for k,(n,p) in counts.items()))
    return dict(questions_programs=count,causes=counts,groups={k:breakdown(v) for k,v in groups.items()},
                forms={k:breakdown(v) for k,v in kinds.items()},witnesses=examples)
d.with_suffix('.json').write_text(json.dumps(collect(),sort_keys=True,indent=2,ensure_ascii=False)+'\n')
