"""Count retained omissions by diagnostic, display node and reason. No pass/fail use."""
from read import files,get,Path,json,collections,os,sys
from concurrent.futures import ProcessPoolExecutor
from xml.etree import ElementTree as ET

def check(job):
    key,f=job
    d=get(f)
    entries=[g for g in d['audit']['gaps'] if g.get('reason')=='word limit']
    if not entries:return []
    panels={k:list(ET.fromstring(d[k+'_panel']).iter()) for k in ['timeline','code']}
    result=[]
    for g in entries:
        node=panels[g['panel']][g['node']] if 'node' in g else None
        result.append(dict(program=str(f.relative_to(Path(os.environ['RUNDIR'])/'big'/key))[:-2],v=key,
              mark=node is not None and node.get("data-rv-id"),gap=g))
    return result
if __name__=='__main__':
    todo=[(key,f) for key in sys.argv[1:] for f in files(key)]
    stats=collections.Counter(x for x,f in todo)
    print(dict(stats),file=sys.stderr)
    counts=collections.Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS',2))) as pool:
        for rows in pool.map(check,todo,chunksize=4):
            for r in rows:
                print(json.dumps(r,ensure_ascii=False))
                counts[(r['v'],r["program"].split('/')[0] if r["program"].startswith(('book/','combos/')) else 'other')]+=1
    print(dict(counts),file=sys.stderr)
