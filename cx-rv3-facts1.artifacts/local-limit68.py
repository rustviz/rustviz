"""Cross-check actual last direct uses against a matching loan release on the same dot."""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import re
B=Path(os.environ['B'])


def one(job):
    tag,path=job
    d=get(path)
    marks=defaultdict(list)
    for x in d['audit']['records']:
        if x['panel']=='timeline':marks[x['body'],x['mark']].append(x)
    for (b,m),q in marks.items():
        ends=defaultdict(list)
        for i,y in enumerate(q):
            if y['fact']['kind']!='End':continue
            l=y['fact']['loan'];place=l['source']['id']
            ends[l['issue'],place['local']].append((i,y,l,place))
        for j,x in enumerate(q):
            f=x['fact']
            if f['kind']not in ('LastUse','DirectLimit') or 'holder'not in f or f['holder']['id']['projection']:continue
            p=re.fullmatch(r'Point\(At\((bb\d+\[\d+\])\)\)',x['witness'])
            if not p:continue
            for i,y,l,place in ends[p[1],f['holder']['id']['local']]:
                yield dict(file=str(path.relative_to(B/tag))[:-2],body=b,mark=m,
                    last=x['id'],end=y['id'],issue=p[1],exit=y['witness'],loan=l,
                    gap=j-i,order='last first'if j<i else 'release first',kind=f['kind'],
                    projection=place['projection'],proofs=[[k['id'],k['fact']['kind'],k['witness'],k['explain'],k['brief']] for k in q])


def check(job):return list(one(job))


if __name__=="__main__":
    counter=Counter();names=set();jobs=[(t,p)for t in sys.argv[1:]for p in files(t)]
    with ProcessPoolExecutor(int(os.getenv("JOBS",3)))as pool:
        for items in pool.map(check,jobs,chunksize=7):
            for r in items:
                print(json.dumps(r,ensure_ascii=False))
                names.add(r["file"])
                counter[r["kind"],r["order"],r["gap"] if r['gap']>0 else 0,str(r["projection"])]+=1
    print('files',len(jobs),'candidates',sum(counter.values()),'in',len(names),counter,file=sys.stderr)
