"""Align hand reviews, re-open every target on the original final SVGs, and
apply only explicitly adjudicated grades. No check or ledger credit uses this."""
from observe_case import *
from concurrent.futures import ProcessPoolExecutor
import csv,json
here=Path(__file__).parent
def tsv(name):
    return list(csv.reader(open(here/name),delimiter='\t',quoting=csv.QUOTE_NONE))
def ids(s):
    return set(map(int,s.split(','))) if s!='-' else set()
def review(rows):
    q,ours,other=rows
    num=q['num']
    assert num==ours[0]==other[0]
    directory=base/sys.argv[1]
    d=rb.Drawing(directory,directory/(q['name']+'.z'))
    t=list(pointer_targets(d))
    b=Body(d,d.bodies[q['body']],t)
    assert b.events[q['index']]==q['raw'],num
    live={p.target:p.m for p in t}
    shown={p['target']:p for p in q['marks']}
    a=ids(ours[2]);c=ids(other[2])
    assert a<=shown.keys()
    problems=[]
    for j in sorted(a|c):
        if j not in live or j not in shown:
            problems.append([j, ('missing' if j not in live else 'not in packet'),live[j].id if j in live else ''])
            continue
        mark=live[j];r=shown[j]
        assert mark.id==r['id'] and list(mark.words)==r['words'] and r['hit'] and list(mark.hit)==r['hit'],(num,j,mark,r)
    return num,a,c,problems
if __name__=='__main__':
    pairs=list(zip(map(json.loads,open(sys.argv[2])),tsv('cp44-hand.tsv'),tsv('cp44-other.tsv'),strict=True))
    co=Counter()
    with ProcessPoolExecutor(max_workers=int(os.getenv('JOBS','3'))) as pool:
        for (q,x,y),(k,ours,theirs,problems) in zip(pairs,pool.map(review,pairs,chunksize=5),strict=True):
            co['rows']+=1
            co[x[1]+y[1]]+=1
            co['mine']+=len(ours)
            co['second']+=len(theirs)
            if x[1]!=y[1]:
                co['different']+=1
                print(k,x[1]+y[1],x[2],y[2],x[3],q['name'].split('/')[-1],sep='\t')
            elif x[1]=='R' and not ours & theirs:
                co['disjoint-R']+=1
                print(k,'disjoint',x[2],y[2],x[3],q['name'].split('/')[-1],sep='\t')
            if problems:
                co['invalid']+=len(problems)
                print(k,'invalid',x[1]+y[1],y[2],problems,sep='\t')
    print(co,file=sys.stderr)
    if (here/'cp44-resolve.tsv').exists():
        adjudicated={r[0]:r for r in tsv('cp44-resolve.tsv')}
        with open(here/'cp44-final.tsv','w')as out:
            for q,x,y in pairs:
                k=x[0]
                if x[1]!=y[1]:
                    assert k in adjudicated,k
                g=adjudicated.get(k,x)
                assert g[0]==k
                print(*g,sep='\t',file=out)
