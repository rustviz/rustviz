"""Count transitions in call signs by their source MIR location."""
from pathlib import Path
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip,json,os,sys
a,b=map(Path,sys.argv[1:3])

def calls(root,k):
    d=json.loads(gzip.decompress((root/'pages'/(k+'.json.gz')).read_bytes()))['checks']
    witnesses={b['body']:b for b in d['witnesses']}
    marks=d['marks']
    results=defaultdict(list)
    for mid,j in marks['elements']:
        m=marks['list'][j]
        if m['kind'] not in ('Arrow','Call','Function'):continue
        for body,reason in m['reason']['parts']:
            for c in reason['causes']:
                transfer=c['data'].get('Event',{}).get('what',{}).get('Transfer',{})
                for tag,t in transfer.items():
                    for role in ['from','to']:
                        tip=t[role]
                        if isinstance(tip,dict):tip=tip.get('at',tip)
                        if not isinstance(tip,dict) or 'Call' not in tip:continue
                        n=tip['Call']
                        w=witnesses[body]
                        other=t['from' if role=='to' else 'to']
                        if isinstance(other,dict) and 'at' in other:other=other['at']
                        origin='other'
                        if isinstance(other,dict) and 'Column' in other:
                            s=other['Column'][0]
                            temp=w.get('temporaries',{}).get(str(s))
                            origin=temp[0] if temp else 'name or projection'
                        results[body,n].append([origin,tag,mid])
    return results

def one(k):
    left=calls(a,k)
    right=calls(b,k)
    changes=[]
    for sign,src,dst in [('lost',left,right),('gained',right,left)]:
        for body,n in src.keys()-dst.keys():
            roles=sorted({e[0]+' '+e[1]for e in src[body,n]})
            changes.append([sign+' '+', '.join(roles),k,body,n,src[body,n]])
    return len(left),len(right),changes

if __name__=='__main__':
    keys=[k for k,v in json.loads((b/'sources.json').read_bytes()).items() if '/rustviz-plugin/tests/' in v]
    counts=Counter();programs=defaultdict(set);examples={}
    before=after=0
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(b/'signs.jsonl').open('w') as f:
        for l,r,changes in pool.map(one,keys,chunksize=7):
            before+=l;after+=r
            for entry in changes:
                k,p=entry[:2]
                counts[k]+=1;programs[k].add(p)
                examples.setdefault(k,entry[1:])
                print(json.dumps(entry),file=f)
    cases={k:[n,len(programs[k])]for k,n in counts.most_common()}
    (b/'signs.json').write_text(json.dumps(dict(programs=len(keys),before=before,after=after,cases=cases,examples=examples),indent=2)+'\n')
    print(len(keys),before,after,cases)
