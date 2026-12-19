"""Find the literal switch from its exact input. Delete that one directed
edge and require the credited use itself to be unreachable from entry.
No constant folding. Both outgoing edges must be present in rustc's graph.
"""
from read import *
import gzip,csv,re
tag,ledger=sys.argv[1:3]
root=Path(os.environ['RUNDIR'])/'big'
keys=collections.defaultdict(set)
for r in csv.reader(open(root/(ledger+'-keys.tsv')),delimiter='\t'):
    keys[r[3]].add(tuple(map(int,r[4:6])))
def path(g,x,cut=None):
    seen=set()
    q=[0]
    while q:
        n=q.pop()
        if n==x:return True
        if n in seen:continue
        seen.add(n)
        q.extend(v for v,_ in g[n]['targets'] if (n,v)!=cut and not g[v]["cleanup"])
    return False
counts=collections.Counter()
for row in gzip.open(root/(ledger+'.ledger.gz')):
    d=json.loads(row)
    n=d["program"]
    if n not in keys:continue
    raw={q["body"]:q for q in map(json.loads,zlib.decompress((root/tag/(n+".rustc")).read_bytes()).splitlines())}
    for e in d["events"]:
        k,j=e['body'],e['index']
        if (k,j) not in keys[n]:continue
        b=raw[k];g=b['blocks']
        tests=[]
        for i,q in enumerate(g):
            if not q.get('switch') or q.get('tested') is None:continue
            src=q['tested']
            prior=[a for a in b['events'] if a['place']==src and a["k"]in ('Assignment','CallResult')]
            if len(prior)!=1 or prior[0].get('bool') is None or not prior[0]['constant']:continue
            to=dict(q['switch'])
            for value in (0,1):
                dest=to.get(str(value),q['otherwise'])
                other=to.get(str(1-value),q['otherwise'])
                edge=i,dest
                assert [dest,0] in q["targets"] and [other,0] in q["targets"]
                arrive=e['at'][0]
                if dest==other or not path(g,arrive):continue
                if path(g,arrive,edge) and not (e['at']==q['end'] and e['to']==[dest,0]):continue
                tests.append((i,dest,other,prior[0]['bool'],bool(value)))
        cues=[]
        for c in e['links']:
            for hit in d['claims'][c]["cites"]:
                t=d["targets"][str(hit["target"])]
                for style in range(2):
                    # Include the preceding condition of a coordinated statement.
                    words=t['sentences'][style]
                    end=sum(hit[("explain","brief")[style]])
                    found=re.findall(r'the Boolean constant tests (true|false)',' '.join(words[:end]))
                    if found:
                        cues.append(found[-1]=='true')
        matched=[t for t in tests if set(cues)=={t[4]}]
        if len(matched)!=1: print('CHECK',n,k,j,cues,tests)
        else:
            source,dest,other,literal,edge=matched[0]
            print(n,k,j,'bb%d→bb%d (other bb%d)'%(source,dest,other),literal,edge,sep='\t')
            counts[literal,edge]+=1
print("proved",counts,"of",sum(map(len,keys.values())),file=sys.stderr)
assert sum(counts.values())==sum(map(len,keys.values()))
