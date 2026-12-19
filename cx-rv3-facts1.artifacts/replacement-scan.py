"""Diagnostic only. Join every drop explanation to the same rustc slot.
No credit from product data. Check the independent words separately."""
from read import *
from collections import Counter,defaultdict
import re,csv,multiprocessing
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
def inspect(vf):
    tag,f=vf
    stats=Counter(figures=1)
    rel=str(f.relative_to(B/tag))[:-2]
    result=get(f)
    allrows=result['audit']['records']
    groups=defaultdict(list)
    for r in allrows:
        if r['panel']=='timeline':groups[r['body'],r['node']].append(r)
    relevant=[rows for rows in groups.values() if any(r['fact']['kind']=='Drop' or r.get('refill')for r in rows)]
    if not relevant:return stats,[]
    bodies={b['body']:b for b in map(json.loads,zlib.decompress(f.with_suffix('.rustc').read_bytes()).splitlines()) if 'body'in b}
    def loc(e):return 'bb%d[%d]'%tuple(e)
    def at(r):return re.search(r'bb\d+\[\d+\]',r['witness'])[0]
    replace={(who,loc(x['at'])):x for who,b in bodies.items()for x in b['events'] if x['k']=='DropSite'and x['replace']}
    findings=[]
    for group in relevant:
        h=group[0];who=h['body'];by=defaultdict(set)
        for r in group:
            fact=r['fact']
            if fact['kind']in ('Store','WriteThrough')and 'dest'in fact:
                by[str(fact['dest']['id'])].add(at(r))
        def add(key,p,t):
            stats[key]+=1
            findings.append((tag,rel,h['mark'],who,h['node'],key,p,t,' | '.join(str(r['id'])+' '+r['fact']['kind']+' '+r['witness']+' '+r['explain'] for r in group)))
        for dest,sites in by.items():
            if len(sites)>1:add("several stores",dest,len(sites))
        for r in group:
            fact=r['fact']
            if fact['kind']!='Drop':continue
            stats['drop facts']+=1
            q=replace.get((who,at(r)))
            if not q:continue
            stats['replacements']+=1
            place=fact['place']['id']
            cat=fact['decision']+('.'+fact['how'] if fact.get('how') else '')
            cat+=' flagged' if fact['flag'] else ''
            cat+=' child' if q['place']!=place else ''
            cat+=' same' if loc(q['normal'])in by.get(str(place),())else ' apart'
            add(cat,fact['place']['name'],loc(q['normal']))
    return stats,findings
if __name__=='__main__':
    tag=sys.argv[1]
    jobs=[(k,f)for k in (tag,"examples-"+tag,"generated-"+tag) for f in files(k)]
    stats=Counter()
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    with ProcessPoolExecutor(int(os.environ.get('JOBS',3)),mp_context=multiprocessing.get_context("fork"))as pool:
        for st,rows in pool.map(inspect,jobs,chunksize=4):
            stats.update(st);w.writerows(rows)
    print(stats,file=sys.stderr)
