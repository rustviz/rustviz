from read import *
import csv,multiprocessing,re
from concurrent.futures import ProcessPoolExecutor
root=Path(os.environ["RUNDIR"])/"big"
def inspect(p):
    tag,file=p
    cases=[]
    r=[x for x in get(file)['audit']['records'] if x["home"].startswith("Operand(") and x["fact"]["kind"]=="Store"]
    if not r:return []
    bodies={b['body']:b for b in map(json.loads,zlib.decompress(file.with_suffix('.rustc').read_bytes()).splitlines())}
    for x in r:
        b=bodies[x["body"]]
        point=list(map(int,re.findall(r'\d+',x["home"])))
        assignments=[e for e in b['events'] if e.get('at')==point and e['k']=='Assignment']
        uses=[e for e in b['events'] if e.get('at')==point and e['k']in('Copy','Move')]
        cases.append([str(file.relative_to(root/tag))[:-2],x["body"],x["home"],x["mark"],x["fact"]["dest"]["name"],
                      str(x["fact"]["origin"]), ','.join(q['op'] for q in assignments),','.join(q['k']for q in uses),
                      x["explain"],str(uses[0]['place'])if uses else '-'])
    return cases
if __name__=='__main__':
    items=[(tag,f)for tag in sys.argv[1:]for f in files(tag)]
    kinds=collections.Counter();w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    with ProcessPoolExecutor(3,mp_context=multiprocessing.get_context('fork'))as pool:
        for rows in pool.map(inspect,items,chunksize=12):
            for r in rows:
                w.writerow(r)
                kinds[r[6],r[7]]+=1
    print(len(items),sum(kinds.values()),kinds,file=sys.stderr)
