"""Find mixed automatic drops and scope-only exits for directed review.
This uses producer proof metadata for selection only. The branch checks
in a separate pass read compiler data and the final drawing."""
from read import *
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['B'])
def scan(f):
    d=get(f)
    groups=collections.defaultdict(list)
    for p in d['audit']['records']:
        kind=p['fact']['kind']
        if p['panel']=='timeline' and kind in ('Drop','StorageEnd') and p['fact'].get('place'):
            place=p['fact']['place']['id']
            if not place['projection']:
                groups[p['body'],p['node'],place['local']].append(p)
    for key,q in groups.items():
        if {p['fact']['kind'] for p in q}=={'Drop','StorageEnd'}:
            yield dict(file=str(f.relative_to(B)).split('/',1)[1][:-2],tag=f.relative_to(B).parts[0],
                 body=key[0],node=key[1],local=key[2],mark=q[0]['mark'],
                 labels=[p.get('label') for p in q],
                 kinds=[p['fact']['kind'] for p in q],
                 words=[p['brief']for p in q],witness=[p['witness']for p in q])
def run(f):return list(scan(f))

if __name__=='__main__':
    fs=[f for t in sys.argv[1:]for f in files(t)]
    stats=collections.Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS',2))) as pool:
        for rows in pool.map(run,fs,chunksize=8):
            for r in rows:
                stats[(r['tag'],any(l is None for l in r['labels']))]+=1
                print(json.dumps(r,ensure_ascii=False))
    print(len(fs),stats,file=sys.stderr)
