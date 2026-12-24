"""Reconcile the raw lifetime audit with rustc's binding identities.
The compiler reports both the hidden local and named binding. An alias
needs an actual dereference and the original place on the same column.
A use of the pointer itself fails, even if both names and spans match.
"""
import gzip,sys,json,os,re
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent))
from written_names import positions,dereference,capture_heading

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

def capture(body,src,q,label):
    if body['kind']!='Closure' or q['local']!=1 or not body['vars'][1]['arg']:return False
    matches=[n for n in body['vars'][1]['names'] if n['place']['projection'] and
             n['place']['projection']==q['projection'][:len(n['place']['projection'])]]
    if len(matches)!=1:return False
    label=re.sub('[₀-₉]+','',label)
    return bool(positions(body,src,label,q))

def check(pair):
    root,key,path=pair
    src=Path(path).read_bytes()
    doc=json.load(gzip.open(root/'pages'/(key+'.json.gz')))
    cs=doc['checks']
    compiler={b['body']:b['vars'] for b in cs['rustc']}
    table={b['body']:b for b in cs['witnesses']}
    stats=Counter()
    checked=set()
    visible=defaultdict(lambda:defaultdict(set))
    uses=defaultdict(set)
    loops=defaultdict(list)
    captures=defaultdict(set)
    raw={b['body']:b for b in cs['rustc']}
    def environment(b,s):
        return table[b]['temporaries'].get(str(s),[None])[0]=='Capture'
    def field(b,mid,q,name,kind):
        # By-value FnOnce can have both a visible field and an
        # anonymous environment with its own elaborated Drop.
        if not q['projection'] and q['local']==1 and raw[b]['kind']=='Closure':
            life=table[b]['lifetimes'].get('1')
            var=compiler[b][1]
            location=re.fullmatch(r'\{closure@(?:.*/)?([^/]+?:\d+:\d+): \d+:\d+\}',var['ty'])
            # The raw MIR must identify a particular closure, with
            # its concrete location. Such a location on the page is a leak.
            if (location and name=='the temporary closure' and
                var['arg'] and var['needs_drop'] and life and 'Drop' in life[0] and
                life[1][0] and life[1][1]['frequency']!='Never' and
                any(not x['cleanup'] and x['runtime'][0] in life[1][1]['blocks']
                    and x.get('place',{}).get('local')==1 for x in raw[b]['runtime'])):
                stats['closure with its own drop']+=1
                return
        projected = capture_heading(compiler[b][q["local"]], q)
        if projected and kind == "column":
            ident, expected = projected
            if re.sub("[₀-₉]+", "", name) != expected or expected == ident:
                bad.append(["capture dereference", b, mid, q, name, expected])
                return
            stats["full capture projection"] += 1
            name = ident
        if not capture(raw[b],src,q,name):
            bad.append(['capture mismatch',b,mid,q,name])
            return
        if capture(raw[b],src,dict(q,projection=[]),name) or capture(raw[b],src,q,'wrong_'+name):
            bad.append(['missed wrong capture',b,mid,q,name])
            return
        if 'r#' in name:
            if capture(raw[b],src,q,name.replace('r#','')):
                bad.append(['accepted missing raw prefix',b,mid,q,name])
                return
            stats['missing raw prefix rejected']+=1
        stats['projected capture '+kind]+=1
        stats['wrong capture rejected']+=1
        stats['environment rejected']+=1
        captures[b,q['local']].add(kind)
    bad=[]
    def guard(body,p):
        return bool(compiler[body][p['local']].get('guard_ref'))
    headers=defaultdict(list)
    labels={}
    for m in cs['marks']['list']:
        if m['kind']!='Header':continue
        c=m['on']['Column']
        for p in c['places']:
            if not p['projection']:labels[c['body'],p['local']]=c['label']
            if p['projection']==['deref'] and guard(c['body'],p):
                headers[c['body'],p['local']].append(c)
    def binder(b,q,name):
        # The raw name lives at a byte span. The displayed name
        # includes the subscript on precisely this binding's header.
        cols=headers[b,q['local']]
        if len(cols)!=1:return False
        c=cols[0]
        targets=[p for p in c['places'] if linked(compiler[b],q,p)]
        return len(targets)==1 and name['text']==c['label'] and any(
            name.get('var')==u['name']==re.sub('[₀-₉]+$','',c['label']) and
            positions(raw[b],src,u['name'],targets[0])
            for u in compiler[b][q['local']]['names'])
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
                if environment(b,q['local']):
                    field(b,mid,q,c['label'],'column')
                    continue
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
            bodies=[m['body']] if len(parts)<=1 else [b for b,r in parts if name in names(r)] or [m['body']]
            for b in bodies:
                if b not in compiler:continue
                i=q['local']
                if environment(b,i):
                    field(b,mid,q,name.get('var') or name['text'],'name')
                    continue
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
                elif q['projection']==['deref'] and not binder(b,q,name):
                    bad.append(['wrong binder',b,mid,name])
                elif q['projection']==['deref'] and binder(b,q,dict(name,text=name['text']+'₂')):
                    bad.append(['missed wrong heading',b,mid,name])
                elif q['projection']==['deref']:
                    stats['detected wrong heading']+=1
                    stats['dereferenced name']+=1
                else:stats['dereferenced name']+=1
    proven=set()
    for (b,s),seen in captures.items():
        for kind in seen:
            proven.add(('error '+kind+' without lifetime',key,b,str(s)))
        # A keeper of a loan of a captured place. Repeat ALL of the
        # lifetime test, looking up the named field, not just its root.
        if 'column' not in seen:continue
        for index,(cause,proof) in table[b]['lifetimes'].items():
            if 'Keeper' not in cause:continue
            at,live,by,chain=proof
            loan=cause['Keeper']['loan']
            q=raw[b]['loans'][loan]['place']
            if q['local']!=s:continue
            if not (at and any(f['id']==loan for f in live) and by==[int(index)] and
                    chain['loan']==loan and chain['via'] and
                    any(capture(raw[b],src,q,n['name'].replace('__','.'))
                        for n in compiler[b][s]['names'])):
                bad.append(['keeper of capture',b,s,index,q])
                continue
            proven.add(('error keeper',key,b,index))
            stats['keeper of named capture']+=1
    for b,s in set(visible)|set(uses):
        places=visible[b,s]
        if not places or any(len(v)!=1 for v in places.values()):
            bad.append(['column count',b,s,{k:sorted(v)for k,v in places.items()}])
        else:
            if visible[b,s]:proven.add(('error column without lifetime',key,b,str(s)))
            if uses[b,s]:proven.add(('error name without lifetime',key,b,str(s)))
    for (b,s),seen in loops.items():
        body=next(v for v in cs['rustc'] if v['body']==b)
        if all(dereference(body,src,n['place'],n.get('var'),n['text'],labels) for n in seen):
            assert not any(dereference(body,src,n['place'],n['var'],n['text']+'₂',labels)for n in seen)
            stats['reborrow from named reference']+=1
            stats['wrong reborrow name rejected']+=1
            proven.add(('error name without lifetime',key,b,str(s)))
        elif all(map(loop_label,seen)) and loop_receiver(body,s):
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
    paths=json.loads((root/'sources.json').read_bytes())
    keys=sorted(paths)
    raw={tuple(x[:4]) for x in map(json.loads,(root/'visible-temps.jsonl').open())}
    total=Counter();prog=Counter();proven=set();bad=[]
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for (counts,ok,misses),key in zip(pool.map(check,((root,k,paths[k]) for k in keys),chunksize=8),keys):
            total.update(counts);prog.update(counts.keys())
            proven.update(ok);bad.extend([[key,*m]for m in misses])
    out={'counts':{k:[v,prog[k]] for k,v in total.items()},'raw':len(raw),'verified':len(raw&proven),
         'unresolved':sorted(raw-proven),'failures':bad}
    print(root.name,'raw lifetime flags',len(raw),'verified',len(raw&proven),'unresolved',len(raw-proven),
          'failures',len(bad),'marks/programs',out['counts'])
    (root/'guard-alias.json').write_text(json.dumps(out,indent=2)+'\n')
    assert not bad and not raw-proven
