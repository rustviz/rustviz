"""Reconcile the raw lifetime audit with rustc's binding identities.
The compiler reports both the hidden local and named binding. An alias
needs an actual dereference and the original place on the same column.
A use of the pointer itself fails, even if both names and spans match.
"""
import gzip,sys,json,os,re
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

def names(x):
    if isinstance(x,list):
        for v in x:yield from names(v)
    elif isinstance(x,dict):
        if 'text' in x and x.get('place'):yield x
        for v in x.values():yield from names(v)

def linked(vars,alias,other):
    a,b=vars[alias['local']],vars[other['local']]
    if not a['guard_ref'] or not a['ref'] or b['guard_ref']:return False
    if alias['projection']!=['deref',*other['projection']]:return False
    return any(x['name']==y['name'] and x['source']['span']==y['source']['span']
               for x in a['names'] for y in b['names'])

def loop_receiver(body,s):
    """Require a borrow chain from an implicit binding to IteratorNext.

    A loop can have another holder beside the iterator. That does not
    make the generated iterator a user-defined variable or a column.
    """
    var=body['vars'][s]
    if not any('Desugaring(ForLoop)' in n['source']['lowering'] for n in var.get('names',())):
        return False
    for block in body['blocks']:
        if block.get('lang')!='IteratorNext' or not block['real'] or block['cleanup']:continue
        # Follow each dereference of a reservation or borrow in this
        # call's own operand construction, right back to the iterator.
        args=[x for x in body['events'] if x['at'][0]==block['end'][0]]
        for arg in args:
            if arg['at']!=block['end'] or arg['k'] not in ('Move','Copy') or arg.get('op')!='Call':
                continue
            q=arg['place']
            for x in sorted(args,key=lambda x:-x['at'][1]):
                if x['k'] in ('Borrow','Reservation') and x.get('store')==q:
                    q=x['place']
                    if q==dict(local=s,projection=[]):return True
                    if q['projection']!=['deref']:break
                    q=dict(local=q['local'],projection=[])
    return False

def loop_label(name):
    return name['text']=='the loop' and name.get('var') is None and not name['place']['projection']

def check(pair):
    root,key=pair
    doc=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
    cs=doc['checks']
    compiler={b['body']:b['vars'] for b in cs['rustc']}
    table={b['body']:b for b in cs['witnesses']}
    stats=Counter()
    checked=set()
    visible=defaultdict(lambda:defaultdict(set))
    uses=defaultdict(set)
    loops=defaultdict(list)
    bad=[]
    def guard(body,p):
        return bool(compiler[body][p['local']].get('guard_ref'))
    def keeper_name(body,p):
        # The inspector prints fully qualified paths. Product type names
        # use rustc's forced trimmed paths, including nested & and &mut.
        ty=compiler[body][p['local']]['ty']
        return 'the temporary '+re.sub(r'\b(?:\w+::)+(?=\w+)', '', ty)
    def keeper(body,p):
        life=table[body]['lifetimes'].get(str(p['local']))
        if life is None or 'Keeper' not in life[0]:return False
        # A genuine temporary surviving the operation. The standard
        # lifetime check also examines the loan and its holder chain.
        return life[1][2]==[p['local']]
    for mid,ix in cs['marks']['elements']:
        m=cs['marks']['list'][ix]
        for ep in (m.get('on'),m.get('to')):
            if not isinstance(ep,dict) or 'Column' not in ep:continue
            c=ep['Column']
            b=c['body']
            if (b,c['hash']) in checked:continue
            checked.add((b,c['hash']))
            for q in c['places']:
                if not guard(b,q):continue
                if not q['projection'] and keeper(b,q):
                    if c['label']!=keeper_name(b,q) or c['places']!=[q]:
                        bad.append(['keeper not anonymous',b,mid,c])
                    else:stats['temporary across a gap']+=1
                    continue
                targets=[p for p in c['places'] if linked(compiler[b],q,p)]
                if len(targets)!=1:
                    bad.append(['unmatched',b,mid,q,c['places']])
                    continue
                stats['same named binding']+=1
                # Each projected field is allowed its own column,
                # but all uses of that field must share it.
                projection=json.dumps(q['projection'],sort_keys=True)
                visible[b,q['local']][projection].add(c['hash'])
                if linked(compiler[b],dict(q,projection=q['projection'][1:]),targets[0]):
                    bad.append(['missed plain pointer',b,mid,q])
                else:stats['detected missing dereference']+=1
                if linked(compiler[b],q,q):
                    bad.append(['missed hidden column',b,mid,q])
                else:stats['detected missing binding']+=1
        for name in names(doc['claims'].get(mid,[])):
            q=name['place']
            parts=m['reason']['parts']
            bodies=[m['body']] if len(parts)<=1 else [b for b,r in parts if name in names(r)]
            for b in bodies:
                if b not in compiler:continue
                i=q['local']
                if str(i)in table[b]['temporaries'] and str(i)not in table[b]['lifetimes'] and not guard(b,q):
                    loops[b,i].append(name)
                if not guard(b,q):continue
                if not q['projection'] and keeper(b,q):
                    who=keeper_name(b,q)
                    if name['text'] not in {who,'what '+who+' points to'}:
                        bad.append(['wrong keeper name',b,mid,name])
                    else:stats['keeper name']+=1
                    continue
                uses[b,q['local']].add(mid)
                if q['projection'][:1]!=['deref']:
                    bad.append(['named pointer',b,mid,name])
                elif q['projection']==['deref'] and not any(
                      name['text']==u['name'] for u in compiler[b][q['local']]['names']):
                    bad.append(['wrong binder',b,mid,name])
                else:stats['dereferenced name']+=1
    proven=set()
    for b,s in set(visible)|set(uses):
        places=visible[b,s]
        if not places or any(len(v)!=1 for v in places.values()):
            bad.append(['column count',b,s,{k:sorted(v)for k,v in places.items()}])
        else:
            if visible[b,s]:proven.add(('error column without lifetime',key,b,str(s)))
            if uses[b,s]:proven.add(('error name without lifetime',key,b,str(s)))
    for (b,s),seen in loops.items():
        body=next(v for v in cs['rustc'] if v['body']==b)
        if all(map(loop_label,seen)) and loop_receiver(body,s):
            if loop_label(dict(seen[0],text='iter')) or loop_receiver(body,0):
                bad.append(['missed wrong loop identity',b,s])
                continue
            stats['verified iterator']+=1
            stats['wrong iterator rejected']+=1
            stats['wrong iterator spelling rejected']+=1
            proven.add(('error name without lifetime',key,b,str(s)))
    return stats,proven,bad

if __name__=='__main__':
    root=Path(sys.argv[1])
    keys=sorted(json.loads((root/'sources.json').read_bytes()))
    raw={tuple(x[:4]) for x in map(json.loads,(root/'visible-temps.jsonl').open())}
    total=Counter();prog=Counter();proven=set();bad=[]
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for (counts,ok,misses),key in zip(pool.map(check,((root,k) for k in keys),chunksize=8),keys):
            total.update(counts);prog.update(counts.keys())
            proven.update(ok);bad.extend([[key,*m]for m in misses])
    out={'counts':{k:[v,prog[k]] for k,v in total.items()},'raw':len(raw),'verified':len(raw&proven),
         'unresolved':sorted(raw-proven),'failures':bad}
    print(root.name,'raw lifetime flags',len(raw),'verified',len(raw&proven),'unresolved',len(raw-proven),
          'failures',len(bad),'marks/programs',out['counts'])
    (root/'guard-alias.json').write_text(json.dumps(out,indent=2)+'\n')
    assert not bad and not raw-proven
