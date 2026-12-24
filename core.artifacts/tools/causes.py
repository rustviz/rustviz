"""Count cases and distinct programs. Preserve raw diagnostic labels as evidence."""
import sys,json,collections
from pathlib import Path
d=Path(sys.argv[1])
gaps=[json.loads(l) for l in open(d/'gaps.jsonl') if l.startswith(('["accepted','["refused','["reason '))]
answers=[json.loads(l) for l in open(d/'reread.jsonl')]
causes=collections.defaultdict(list)
evidence={}
other=collections.defaultdict(list)
for (k,prog,row,name,op,reply,state),(p,r,v,a,ok,full,same) in zip(gaps,answers,strict=True):
    assert (prog,row,name,op)==(p,r,v,a) and same
    if k.startswith("reason "):
        other[k].append(p);continue
    tests=[(code,l) for code,_,spans in full for l in spans if l[0]==row]
    err=[code for code,l in tests if l[3]]
    local=state[-1]
    if op=='move' and any(code=='E0382' and 'previous iteration' in (l[2] or '') for code,l in tests):
        why='probe moved itself in loop'
    elif local[-1]=='Capture':
        why='capture projection treated as local'
    elif any('in pattern guard' in msg for _,msg,_ in full):
        why='guard binding treated as ordinary local'
    elif k.startswith('accepted invalidated'):
        why='invalidation overstates restriction'
    elif k.startswith('refused E0384'):
        why='first assignment inside loop or join'
    elif k.startswith('refused E0506'):
        why='assignment across dereference'
    elif k.startswith(('refused E0499','refused E0502','refused E0503','refused E0505')):
        why='conflict on stored reference'
    elif k.startswith('accepted no-parent-value'):
        why='write through union'
    elif '.' in v:
        why='unresolved field or binding identity'
    elif k.startswith(('accepted uninitialized','accepted immutable')):
        why='unresolved binding identity'
    else:why='not yet classified'
    causes[why].append(p)
    evidence.setdefault(why,[p,r,v,a,reply,state,full])
summary={k: [len(v),len(set(v))] for k,v in causes.items()}
print(sum(c for c,n in summary.values()),len(summary))
for label,(c,n) in sorted(summary.items()):print(f'{label} {c}/{n}')
(d/'causes.json').write_text(json.dumps({'questions/programs':summary,'example':evidence,'agreement_reason_gaps':{k:[len(v),len(set(v))] for k,v in other.items()}},sort_keys=True,indent=2)+'\n')
