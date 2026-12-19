"""Independent source token and geometry test on additional icons. Inventory
closed proofs for which placement could not find a semantic surface."""
from read import *
import gzip,re
from collections import Counter
b=Path(os.environ["B"]);m=sys.argv[1]
counts=Counter()
with gzip.open(b/(m+'-unplaced.tsv.gz'),'wt') as out,gzip.open(b/(m+'-icons.tsv.gz'),'wt') as errors:
 for f in files(m):
    name=str(f.relative_to(b/m))[:-2];d=get(f);a=d.get('audit')
    if not a:continue
    tag='combo' if name.startswith('combos/') else 'book' if name.startswith('book/') else 'rest'
    for g in a['gaps']:
        if g.get('reason')!='no related visible surface':continue
        fact=g['fact'];k=fact['kind'];counts[tag,k]+=1
        print(name,g['body'],k,g['words'],g['route'],json.dumps(fact),sep='\t',file=out)
    if not 'data-rv-call=' in d['timeline_panel']:continue
    timeline=ET.fromstring(d['timeline_panel']);code=ET.fromstring(d['code_panel'])
    tokens={(r.get('data-rv-line'),n.get('hash'),n.text) for r in code.iter() if r.get('data-rv-kind')=='code_line' for n in r.iter() if n.get('class')=='fn'}
    for n in timeline.iter():
        if not n.get('data-rv-call'):continue
        k=n.get('data-rv-line'),n.get('data-hash'),n.get('data-rv-var')
        reason=None
        if k not in tokens:reason='token'
        elif n.text!='f' or 'fn-trigger' not in n.get('class','').split() or 'tooltip-trigger' not in n.get('class','').split():reason='icon'
        else:
            for other in timeline.iter():
                if other is n:continue
                if other.get('data-rv-kind') not in ('fn','header') and other.get('cx') is None:continue
                if abs(float(other.get('x',other.get('cx','-100')))-float(n.get('x')))<14 and abs(float(other.get('y',other.get('cy','-100')))-float(n.get('y')))<14:
                    reason='collision';break
        ids=n.get('data-rv-proofs','').split()
        counts[tag,'icons']+=1
        if not ids:counts[tag,'orphan icon']+=1
        for token in ids:
            i=int(token.split(':')[0]);r=a['records'][i]
            op=n.get('data-rv-call').split(':',1)[1]
            if op not in r['route'] and op not in r['witness']:
                f=r['fact']
                if f.get('visit'):
                    body,(bb,idx)=f['visit']
                    ok=n.get('data-rv-call')==f'{body}:bb{bb}[{idx}]' and f.get('frame','').split('::')[-1]==k[-1].split('::')[-1]
                else:
                    origin=f.get('source_call',[])==[op] and f.get('producer','').split('::')[-1]==k[-1].split('::')[-1]
                    via=re.search(re.escape(op)+r" (\S+) returned this operand",r['evidence'])
                    ok=f'At({op})' in r['context'] and (origin or via and via[1].split('::')[-1]==k[-1].split('::')[-1])
                if not ok:reason='operation' 
            if reason:
                counts[tag,reason]+=1
                print(name,i,reason,k,r['brief'],r['route'],sep='\t',file=errors)
print(counts)
