"""Present a fixed-denominator history of the strict measure by commit."""
from pathlib import Path
from collections import Counter
import json,sys
root,out=map(Path,sys.argv[1:3])
snapshots=['pages7','strict-086ad00f','strict-576e5f769464','strict-309ae086','strict-0f23164f','strict-5fada488','bands2']
labels=['119282fd','086ad00f','576e5f76','309ae086','0f23164f','5fada488','f5ecb4e7']
counts={}
for folder,label in zip(snapshots,labels,strict=True):
    r=root/folder
    def get(name):
        return json.loads((r/(name+'.json')).read_bytes())
    assert get('summary')['statuses']=={'ok':4706}
    assert get('trace-differences')==[]
    proof=get('instruction-proof')['cases']
    raw=get('truth-all')['questions_programs']
    matched=get('accounted')['cases']
    assert proof['all']==matched['all']==raw['contradicted']
    assert sum(v[0]for k,v in proof.items() if k.startswith('review '))==proof['review'][0]
    counts[label]=dict(raw=raw,first=matched,frozen=proof,repeat=get('trace-replay'))
out.mkdir(exist_ok=True,parents=True)
(out/'checkpoints.json').write_text(json.dumps(counts,indent=2,ensure_ascii=False)+'\n')
keys=['Raw','First match','Ten proofs']
causes=sorted({k for x in counts.values()for k in x['frozen'] if k.startswith('review ')})
table=['| Decision | '+' | '.join('`'+x+'`'for x in labels)+' |','|---|'+'---:|'*len(labels)]
for title in keys+causes:
    def field(x):
        tab=x['frozen']
        if title==keys[0]:return tab['all']
        if title==keys[1]:return x['first']['review']
        if title==keys[2]:return tab['review']
        return tab.get(title,[0,0])
    vals=[field(x)for x in counts.values()]
    table.append('| '+title.removeprefix('review ')+' | '+' | '.join(f'{n}/{p}'for n,p in vals)+' |')
for (a,u),(b,v)in zip(counts.items(),list(counts.items())[1:]):
    def delta(k):
        return v['frozen'].get(k,[0])[0]-u['frozen'].get(k,[0])[0]
    print(a,'to',b,'review',delta('review'),'changes',', '.join(f'{k[7:]} {delta(k):+d}'for k in causes if delta(k)))
(out/'history.md').write_text('''# The second round by product commit

Every cell gives questions / programs. The first comparison excludes five proven measurement causes. The frozen comparison uses the same ten instruction proofs throughout. [All counts and differences on repeat](checkpoints.json) include the measurement groups. A question can appear once for a dot and once for an arrow. The decisions are counted before regrouping across commits, so a category present only before the switch can also appear here.

'''+'\n'.join(table)+'''

The first and last sets are the exact pages of the two measurements. For every intermediate column I built the recorded sources, drew all 4,706 pages and ran the same strict check. One program, `no_crash/type_names_itself`, remains unchecked by the judge. I recompiled the archives with fresh file times after detecting that Cargo reused a binary on an older source tree. The repeated 086ad00f run on that binary is not a 576e5f76 measurement. The 576e5f76 column is from the verified rebuild. All published columns reproduce the original raw multiset including causes and mark identities. In the 086ad00f run, `learner/generics_stack_limit` has one judgment that changes on a second check. The original contradiction stays in the count.
''')
