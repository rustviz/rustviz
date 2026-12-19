"""Look for a call echoing a preceding statement after release.
Triage only. Require original proof and independent MIR before a change.
"""
from read import *
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
from observe_case import rb
from rv3_words import clauses
from rv3_observe import statement
B=Path(os.environ['B'])
def check(job):
    tag,path=job
    name=str(path.relative_to(B/tag))[:-2]
    d=get(path)
    raw=d['audit']['records']
    related=[x for x in raw if x['fact']['kind']=='Caption' and 'Related'in x['fact']['label']]
    c=Counter(files=1,related=len(related))
    rows=[]
    if related:
        hit=get(B/("hit-"+tag)/(name+".z"))['list']
        for r in related:
            a=r['fact']['label']['Related']
            x=raw[a['original']]
            if x['fact']['kind'] not in ('Borrow','Reserve','Move','Copy'):continue
            for k,y in hit:
                if not y.get("hit")or y['id'] not in (r['mark'],x['mark']):continue
                for style,w in enumerate(y["words"]):
                    body=statement(a[('explain','brief')[style]])[1]
                    seq=[statement(v)[1].lower() for v in clauses(w)]
                    if seq.count(body.lower())>1:
                        c['repetitions']+=1
                        rows.append(dict(file=name,body=x['body'],target=k,style=style,origin=x['id'],call=r['id'],
                                         witness=x['witness'],kind=x['fact']['kind'],statement=body,words=w))
    return c,rows
if __name__=='__main__':
    c=Counter()
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)))as pool:
        for totals,rows in pool.map(check,[(tag,path)for tag in sys.argv[1:]for path in files(tag)],chunksize=5):
            c.update(totals)
            for x in rows:print(json.dumps(x,ensure_ascii=False))
    print(c,file=sys.stderr)
