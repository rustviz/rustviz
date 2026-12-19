"""Select candidate folded deliveries and overwritten elements from proof records.
No coverage inference. Use full underlying MIR and separate readback to judge them.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['B'])

def check(job):
    tag,p=job
    name=str(p.relative_to(B/tag))[:-2]
    raw=get(p)
    outcomes=[]
    stats=Counter(files=1)
    groups=defaultdict(list)
    for x in raw['audit']['records']:
        if x["panel"]=="timeline":groups[x["body"]].append(x)
    for body,items in groups.items():
        facts=[]
        for x in items:
            fact=x['fact']
            kind=fact['kind']
            if kind=='Handoff':
                d=fact["delivery"]
                parcel=d.get("parcel")or{}
                if isinstance(parcel,dict)and 'Success'in parcel:
                    stats['success',tuple(d['destination'])]+=1
                    facts.append((x,'success'))
                if d['or_pattern']:stats["or"]+=1
            if kind=='Consumed' and "extracted by ?" in x['explain']:
                facts.append((x,'consumed'))
                stats["consumed"]+=1
            if kind=='IndirectWrite':
                facts.append((x,'writes'))
                value=fact['via']
                stats["write",tuple(value)if isinstance(value,dict)else value]+=1
        if not facts:continue
        for x,k in facts:
            mark=x["mark"]
            cohort=[q for q in items if q["mark"]==mark]
            if k=='writes'and not any(q['fact']['kind']=='End'for q in cohort):continue
            row=mark.split('@L')[-1].split(':')[0]
            peers=[q for q in items if '@L'+row+':'in q['mark']]
            outcomes.append(dict(file=name,body=body,category=k,id=x['id'],subject=mark,
                at=x['witness'],arm=x['arm'],words=x['explain'],fact=x['fact'],route=x["route"],
                cohort=[q["fact"]["kind"] for q in cohort],
                roster=[[q['id'],q['mark'],q['witness'],q['fact']['kind'],q['brief']]for q in peers]))
    return stats,outcomes
if __name__=='__main__':
    counts=Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS',4)))as pool:
        for n,seq in pool.map(check,[(tag,p)for tag in sys.argv[1:]for p in files(tag)],chunksize=6):
            counts.update(n)
            for x in seq:print(json.dumps(x,ensure_ascii=False))
    print(counts,file=sys.stderr)
