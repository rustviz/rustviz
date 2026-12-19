"""Find every action passed by a call when the combined reading changes.

The serialized anchor can be identical on two builds and still point at
different text. Compare relative positions against *all* dot proofs, using
the bijection of binding68-delta. Check both styles of the actual reached
readings separately from the independently dumped borrowck instructions.
"""
from read import *
import re,runpy
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
from transfer70 import plan
B=Path(os.environ["B"])
tag,prev=sys.argv[1:3]
M=runpy.run_path(str(Path(__file__).with_name("visit70.py")))
bb=M['bb']
label=M['label']

def run(item):
    file,rows=item
    pref={'generated':'generated-','examples':'examples-'}.get(rows[0]['suite'],'')
    opts=prev,tag
    a,z=[get(B/(pref+t)/(file+'.z'))['audit']['records'] for t in opts]
    prior={x['current']:x['prior']for x in rows if x['reason']=='reordered proof'}
    assert set(prior)==set(prior.values()) and len(a)==len(z)
    def old(n):
        return prior.get(n,n)
    markers=defaultdict(list)
    for r in z:
        if r['panel']=='timeline':
            markers[r['node']].append(r)
    hits=None
    out=[]
    for q in z:
        route=q.get('before_dot')
        if not route:continue
        c=q['id'];actions=markers[q['node']]
        before=a[old(c)].get('before_dot')
        one,old_tags=plan(before)
        two,new_tags=plan(route)
        if before==route and not any(k in prior or any(x['id'] in prior for x in markers[z[k]['node']])for k,_ in two):
            continue
        assert old_tags==new_tags and len(one)==len(two),(file,before,route)
        if len(actions)!=len(two):
            assert len(two)==1 and c==actions[0]['id'],(file, len(actions),len(two),q['mark'])
            two=two*len(actions)
            one=one*len(actions)
        if q is not actions[0]:
            assert before==route
            continue
        for action,(i,post),(k,after) in zip(actions,one,two,strict=True):
            assert a[i]['node']==z[k]['node'] and z[k]['role']=='dot'
            for d in markers[z[k]['node']]:
                was=old(d['id'])<i or (post and old(d['id'])==i)
                now=d['id']<k or (after and d['id']==k)
                if was==now:continue
                l,r=(d,action) if now else (action,d)
                if hits is None:hits=get(B/('hit-'+pref+tag)/(file+'.z'))['list']
                reading=[]
                for num,actual in hits:
                    if not actual.get('hit') or actual['id'] not in (q['mark'],d['mark']):continue
                    sequence=[]
                    for style,w in zip(('explain','brief'),actual['words'],strict=True):
                        parts=[p[style] for p in (l,r)]
                        ordered='unresolved'
                        if all(s and w.count(s)==1 for s in parts):
                            x,y=map(w.index, parts)
                            ordered='before' if x<y else 'after' if x>y else 'shared'
                        sequence.append(ordered)
                    reading.append(dict(target=num,id=actual['id'],words=actual['words'],hit=actual['hit'],order=sequence))
                left,right=l,r
                if after:
                    assert action['fact']['kind']=='Relay' and now
                    u=bb(action['route'][-1])
                    right=dict(r,witness="Point(At("+label(u)+"))")
                reason,code,path=M['compare'](file,left,right)
                out.append(dict(file=file,body=q['body'],action=action['mark'],dot=d['mark'],
                         ids=[l['id'],r['id']],kinds=[l['fact']['kind'],r['fact']['kind']],
                         plan=[before,route],words=[(p['explain'],p['brief']) for p in (l,r)],
                         reason=reason,code=code,path=path,reading=reading))
    return out

if __name__=='__main__':
    files=defaultdict(list)
    for x in map(json.loads,open(B/(tag+'-delta70.jsonl'))):
        if x['reason']in ('reordered proof','change insertion','same insertion proof renumbered'):
            files[x['program']].append(x)
    stats=Counter()
    checked=Counter()
    changes=0
    with ProcessPoolExecutor(int(os.environ.get("JOBS","3"))) as pool:
        for g in pool.map(run,files.items(),chunksize=7):
            changes+=bool(g)
            for x in g:
                stats[x['reason']]+=1
                for h in x['reading']:checked.update(h['order'])
                print(json.dumps(x,ensure_ascii=False))
    print("inputs",len(files),"crossings in",changes,"files",dict(stats),"quotes",dict(checked),file=sys.stderr)
    assert not checked["after"]
