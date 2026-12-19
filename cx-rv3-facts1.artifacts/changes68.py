"""List every physical mark change and every changed pointer target.
Replay with the two builds supplied to binding68-delta.py and the two
echo68.py results. Identifiers join records only. Check co-location on
both panels by geometry, variable, row and column and demand both exact
readings match on both builds before attributing a shared tooltip.
"""
from observe_case import *
from read import get,ET
from rv3_observe import statement
from rv3_words import clauses
from collections import Counter, defaultdict
import csv,json,os,re,sys

old,tag=sys.argv[1:3]
counts=Counter()
files=Counter()
programs=defaultdict(lambda: defaultdict(list))
for x in map(json.loads,open(base/(tag+'-conserve.jsonl'))):
    programs[x['program']][x['mark']].append(x)
def echoes(t):
    return Counter((x['file'],x['target'],x['style'],x['statement'].lower(),x['body'],x['witness'])
                   for x in map(json.loads,open(base/(t+'-echo68.jsonl'))))
before,after=map(echoes,(old,tag))
assert not after-before
removed=before-after
def point(n):
    fields=(n.get("cx",n.get("x")),n.get("cy",n.get("y")),n.get("data-rv-line"),
            n.get("data-hash"),n.get("data-rv-var"))
    assert all(fields)
    return fields
def texts(d):
    return {m for m,q in d.items() if any(x['reason']=='raw tooltip or plan'
        and ('data-tooltip-text' in x["delta"] or 'data-tooltip-brief' in x["delta"]) for x in q)}
def edits(q):
    return [x for x in q if x['reason']=='reading']
def clause_list(s):
    return Counter(statement(v)[1].lower() for v in clauses(s))
def amended(x,src):
    details=[]
    for j,(u,v) in enumerate(zip(x['old']['words'],x['new']['words'],strict=True)):
        a,z=map(clause_list,(u,v))
        if a==z:continue
        cut,new=a-z,z-a
        if not new and sum(cut.values())==1 and all(z[w] for w in cut):
            word,=cut
            key,=[key for key in removed if key[:4]==(x['program'],x['target'],j,word)]
            assert removed.pop(key)==1 and z[word]==1
            details.append(f"Keep one statement for the same call at b{key[4]} {key[5]}")
            counts['repeated clause removed in one style']+=1
        elif sum(cut.values())==sum(new.values())==1 and next(iter(cut))[:-1]+' before reassignment.'==next(iter(new)):
            assert any(t['reason']=='different standalone' and t['kind']=='DirectLimit' and
                       t['new'][j].endswith(" before reassignment.") for t in src)
            counts['before reassignment in one style']+=1
        elif not cut and sum(new.values())==1:
            fact,=[t for t in src if t['reason']=='added non-Copy explanation']
            assert fact['new'][j].lower() in new
            counts['non-Copy addition in one style']+=1
        else:
            # Both old variants explicitly name the source, destination
            # and temporary. Require all three in the new alternative.
            want=Counter()
            for word,n in new.items():
                m=re.fullmatch(r"(.+) gets the value moved from (.+) into the temporary\.",word)
                assert m and n==1,(x['program'],word)
                dest,source=m.groups()
                if j:want[f'{source} moves into a temporary for {dest}.']+=1
                else:
                    want[f'this moves {source} into a temporary.']+=1
                    want[f'the assignment to {dest} uses that value.']+=1
                assert any(q['reason']=='different standalone' and q['kind']=='Handoff'
                           and q['new'][j].startswith("With the ") and q['new'][j].lower().endswith(word) for q in src)
            assert want==cut and cut,(x['program'],cut,new)
            counts['conditional handoff restated in one style']+=1
            details.append("Keep the move via the temporary and name its destination in the same sentence")
    return details

def why(q):
    notes=[]
    ordered={x['kind']for x in q if x['reason']=='reordered proof'}
    for x in q:
        r=x['reason']
        if r=='different standalone':
            s=x['new'][0]
            if s.startswith("With the "):
                notes.append('Identify the matching alternative ('+s.split(',')[0]+')')
            elif s.endswith(' before reassignment.'):
                notes.append('Distinguish the old reference from its replacement')
            elif x['kind']=='Reserve':
                notes.append('Keep the path heading on the first fact of the ordered call')
        if r in ('qualified call','qualified caption'):
            notes.append('Name the tested call and selected outcome ('+x['heading'].rstrip(', ')+')')
        if r=='added non-Copy explanation':
            notes.append('State non-Copy for the conditional move of a value needing drop')
        if r=='call before last use and release':
            notes.append('Insert the call at its argument read before the return edge')
        if r=='same insertion proof renumbered':
            notes.append('Retarget the insertion to the same proof after reordering')
        if r=='same full meaning, shifted heading':
            notes.append('Retain the branch or iteration heading as the sentence grouping changes')
    if ordered:
        if 'Relay' in ordered:
            notes.append('Pass the result to the callee before the borrow ends on return')
        if ordered & {'Store','Handoff'}:
            notes.append('Order receipts and uses by the reaching definition')
        if ordered & {'LastUse','DirectLimit'}:
            notes.append('Place the read of the reference at the loan issue or its proven position relative to the receipt')
        if not ordered & {'Relay','Store','Handoff','LastUse','DirectLimit'}:
            assert notes,(ordered,q[0])
    return notes

w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
w.writerow(['suite','program','mark','target','physical change','joined mark','why','MIR or proof order'])
for f,d in sorted(programs.items()):
    suite=next(iter(d.values()))[0]['suite']
    files[suite]+=1
    root=suite+'-' if suite in ('examples','generated') else ''
    panels=[]
    for t in (old,tag):
        p=get(base/(root+t)/(f+'.z'))['timeline_panel']
        nodes=[n for n in ET.fromstring(p).iter() if n.get('data-rv-id')in d]
        index={n.get("data-rv-id"):n for n in nodes}
        assert len(index)==len(nodes)==len(d)
        panels.append(index)
    phys=texts(d)
    for m,q in sorted(d.items()):
        raw=[x for x in q if x["reason"]=="raw tooltip or plan"]
        assert len(raw)<=1
        attrs=" ".join(sorted(raw[0]["delta"])) if raw else ""
        if attrs:counts["raw changes"]+=1
        if m in phys:counts["raw text"]+=1
        reads=edits(q)
        assert len(reads)<=1
        if reads:counts["reading"]+=1
        else:assert attrs=="data-rv-proofs"
        peer=''
        x=reads[0] if reads else None
        if not reads:
            extra,=[t for items in d.values() for t in items if t['reason']=='added non-Copy explanation']
            assert all(t['reason']=='raw tooltip or plan' or
                       (t['reason']=='reordered proof' and t['prior']>=extra['current'] and
                        t['current']==t['prior']+1) for t in q)
            reason=['Renumber only after the additional non-Copy explanation']
        else:
            reason=why(q)
        source=q
        if reads and m not in phys:
            peer,=[t for t in phys if any(all(x[k]['words']==y[k]['words'] for k in ('old','new'))for y in edits(d[t]))
                      and all(point(p[m])==point(p[t])for p in panels)]
            a,z=(panels[1][j].get('data-rv-kind')for j in (m,peer))
            assert {a,z}=={'dot','call'}
            counts['shared '+a]+=1
            source=q+d[peer]
            reason.append('Read together with the co-located '+z)
            reason+=why(d[peer])
        if reads:reason+=amended(x,source)
        proof=[]
        for t in source:
            if 'body'in t and ('occurrence'in t or 'at'in t or 'issue'in t):
                site=t.get('occurrence',t.get('at',t.get('issue')))
                label=f"b{t['body']} {site} "+t.get("kind",t["reason"])
                if 'current'in t:label+=f" #{t.get('prior','+')}→{t['current']}"
                proof.append(label)
            elif t["reason"]=="same full meaning, shifted heading":
                proof.append(f"heading #{t['prior']}→{t['current']}")
            elif t["reason"]=="same insertion proof renumbered":
                proof.append(f"insertion {t['old']}→{t['new']}")
        assert reason and proof,(f,m,reason)
        w.writerow([suite,f,m,x['target'] if reads else '',attrs,peer,
                    '. '.join(dict.fromkeys(reason))+'.',' | '.join(dict.fromkeys(proof))])
        counts["entries"]+=1
assert not removed,list(removed)[:1]
print(len(programs),'programs',files,counts,file=sys.stderr)
