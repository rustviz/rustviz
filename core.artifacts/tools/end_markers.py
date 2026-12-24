"""Verify the cuts after final expressions with type ().

Run after operations.py, with the same three arguments. The semicolon makes
the final expression a statement. Account for each instruction rustc adds
for the result as well as for the marker. Compare the remaining whole
graphs in both directions, including loop back edges and branch outcomes.
"""
from pathlib import Path
import os,sys,time,json,gzip,re,collections
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,str(Path(__file__).resolve().parent))
import operations as op
from collections import Counter,defaultdict
cache=op.args.cache or op.out/'end-markers'
cache.mkdir(exist_ok=True,parents=True)

def match(base,added,position,opts,adds):
    orig=base['points']
    marked=added['points']
    un=dict(added['units'])
    code={x:y for x,_,y in adds}
    points={}
    groups=defaultdict(list)
    for i,((a,b),kind,uses,es) in enumerate(marked):
        m,x=position(a)
        _,y=position(b)
        if m!=None and x==y:
            if a not in code:
                groups[m].append(i)
            elif b==a+1:
                x=y-1
        points[i]=[[x,y],kind,uses,es]
    skip=set()
    unit_writes={}
    for at,ids in groups.items():
        assert [(points[i][1],points[i][2])for i in ids]==[
            ('Other',['Begin']),('Assign',['Store']),('Check',['Mention']),('Other',['Close'])]
        skip.update(ids)
        # The block's implicit () result after the inserted statement.
        after=marked[ids[-1]][-1][0]
        if points[after][0]==opts[at][:2] and points[after][1:3]==['Assign',['Store']] and after in un:
            skip.add(after)
            unit_writes[at]=after
        # If lowering wraps the result in a conversion, it originally
        # passed the value of the tail. Now that value is discarded at
        # the semicolon, and the implicit () at the brace is passed to
        # the very same call. Require this exact storage/use sequence.
        a,b,x,y,kind=opts[at]
        if after in un and points[after][:3]==[[b-1,b],'Other',['Begin']]:
            [make]=points[after][-1]
            if points[make][:3]!=[[b-1,b],'Aggregate',['Store']]:continue
            [invoke]=points[make][-1]
            [name]=[f for n,f,arg in added['calls'] if n==invoke and arg==un[after]]
            [old]=[n for n,f,arg in base['calls'] if f==name and orig[n][0]==[x,y]]
            [finish]=points[invoke][-1]
            assert un[after]==un[make]==un[finish] and points[finish][1:3]==['Other',['Close']]
            [retire]=[n for n,q in points.items() if q[-1]==[ids[0]]]
            assert retire in un and points[retire][1:3]==['Other',['Close']]
            skip.update([after,make,retire])
            points[invoke][0]=orig[old][0]
            points[finish][0]=orig[orig[old][-1][0]][0]
            for n,q in points.items():
                if un.get(n)==un[retire] and q[:3]==[[y-1,y],'Other',['Close']]:
                    q[0]=[x,y]
    before=Counter(str(q[:3])for q in orig)
    fresh=Counter(str(q[:3])for i,q in points.items() if i not in skip)
    extra=fresh-before
    new_temps={}
    for i,((x,y),kind,uses,es) in points.items():
        key=str(points[i][:3])
        if i in un and kind=='Other' and uses==['Begin'] and y in opts and extra[key]:
            new_temps[un[i]]=y
            skip.add(i)
            extra[key]-=1
    for i,((x,y),kind,uses,es) in points.items():
        if i in un and un[i] in new_temps and kind=='Other' and uses==['Close']:
            skip.add(i)
    def norm(n):
        while n in skip:
            [n]=points[n][-1]
        return n
    def delta():
        new=Counter(str(q[:3])for i,q in points.items() if i not in skip)
        return dict(new-before),dict(before-new)
    seen={}
    back={}
    was_goto=set(base['gotos'])
    now_goto=set(added['gotos'])
    # When a tail is used as a statement, writing () into the block's
    # result moves from the tail to the implicit unit at the closing brace.
    # Require that exact result in the same source block.
    deferrable={i:unit_writes[span[1]] for i,(span,kind,uses,es) in enumerate(orig)
                if kind=='Assign' and uses==['Store'] and i in dict(base['units'])
                and span[1] in unit_writes and span==opts[span[1]][2:4]}
    moved={}
    bridges=set()
    def follow(n):
        while n in bridges:n=norm(points[n][-1][0])
        return n

    todo=[(0,norm(0))]
    while todo:
        i,j=todo.pop()
        j=follow(j)
        if i in moved:
            todo.append((orig[i][-1][0],j))
            continue
        if i in deferrable and orig[i][:3]!=points[j][:3]:
            use=deferrable[i]
            assert len(orig[i][-1])==1 and use not in moved.values()
            moved[i]=use
            todo.append((orig[i][-1][0],j))
            continue
        if j in now_goto and i not in was_goto and len(points[j][-1])==1 and j not in seen:
            bridges.add(j)
            todo.append((i,follow(j)))
            continue
        if j in seen or i in back:
            if seen.get(j)!=i or back.get(i)!=j:
                return {},['edge',i,j,seen.get(j),back.get(i),delta()]
            continue
        a,b=orig[i],points[j]
        if (a[:3]!=b[:3] and not (i in was_goto and j in now_goto and not a[2] and not b[2])) or len(a[-1])!=len(b[-1]):
            return {},['point',i,j,a,b,delta()]
        seen[j]=i;back[i]=j
        todo.extend((x,norm(y)) for x,y in zip(a[-1],b[-1]))
    assert len(seen)==len(orig)-len(moved)==len(marked)-len(skip)-len(bridges)
    # Recover the actual incoming edges, retaining which predecessor ran
    # the marker even if its destination has other predecessors.
    marker={ids[0]:at for at,ids in groups.items()}
    via=defaultdict(set)
    for j,i in seen.items():
        for u,n in zip(orig[i][-1],points[j][-1]):
            f=i
            while u in moved:
                f=u
                [u]=orig[u][-1]
            while n in skip or n in bridges:
                if n in marker:via[marker[n]].add((f,u))
                [n]=points[n][-1]
            assert seen[n]==u
    base['entered']=via
    return {at:seen[follow(norm(ids[0]))]for at,ids in groups.items()},None
def one(k):
    t=collections.Counter()
    ex={}
    def add(name,data=None,n=1):
        t[name]+=n
        if data!=None and name not in ex:ex[name]=data
    try:
        p=json.loads(gzip.decompress((op.out/'original'/(k+'.json.gz')).read_bytes()))
        data=Path(op.files[k]).read_text(encoding='utf-8-sig').encode()
        tails={(a,b):(x,y,kind) for ops in p['positions'].values() for side,(a,b,x,y,kind) in ops if side=='before'}
        tails={key:t for key,t in tails.items() if t[2] in ('expression','block expr','macro')}
        types=collections.defaultdict(set)
        for body in p['base']:
            for block,(a,b),unit,never in body['results']:
                types[tuple(block)].add((unit,never))
        opts={}
        for (a,b),(x,y,kind) in tails.items():
            u=types[a,b]
            if not u:add('no type',[a,b,x,y]);continue
            if len(u)>1:add('many types',[a,b,x,y,list(u)]);continue
            unit,never=next(iter(u))
            if not unit:add('never' if never else 'value');continue
            opts[y]=[a,b,x,y,kind]
            add('unit '+kind)
        if not opts:return t,ex
        copy,adds=op.mark(data,opts,b';let _ = 19065u32;')
        file=cache/(k+'.json.gz')
        used=json.loads(gzip.decompress(file.read_bytes())) if file.is_file() else {}
        if used.get('text')==copy.decode():m=used['bodies']
        else:
            m=op.compile_copy('marked',copy)
            file.write_bytes(op.pack(dict(text=copy.decode(),bodies=m)))
        by_id={v['body']:v for v in m}
        pos=op.mapping(adds)
        for body in p['base']:
            altered=by_id[body['body']]
            assert altered['name']==body['name']
            expected,err=match(body,altered,pos,opts,adds)
            if err:
                add(err[0],[k,body['name'],err[1:]])
                continue
            add('preserved')
            for i,(block,left,right,points) in enumerate(body['cuts']):
                if not left or right or left[1] not in opts:continue
                at=left[1]
                y=expected.pop(at,None)
                if y!=None:
                    ways=set(map(tuple,body['ops']['incoming'][i]))
                    actual=body['entered'][at]
                    if ways!=actual:add('wrong incoming',[k,body['name'],opts[at],y,sorted(actual),sorted(ways)])
                    else:add('edges agree')
                if points==([y] if y!=None else []):
                    add('agrees' if y!=None else 'agrees absent')
                else:
                    add('exits',[])
                    ex['exits'].append([body['name'],opts[at],y,points])
                    add('extra' if y==None else 'missing' if not points else 'wrong',[k,body['name'],opts[at],y,points])
            if expected:add('unpaired',[k,body['name'],expected])
        assert t['unit block expr']+t['unit expression']+t['unit macro']==t['agrees']+t['agrees absent']+t['exits']
    except Exception as err:
        if op.args.storage:raise
        add('error '+type(err).__name__,[k,str(err)[:231]])
    return t,ex
def main():
    total=Counter()
    programs=Counter()
    examples={}
    with (op.out/'endings.jsonl').open('w')as f,ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS']))as pool:
        for k,(t,ex) in zip(op.keys,pool.map(one,op.keys)):
            total.update(t)
            programs.update(t.keys())
            for kind,v in ex.items():examples.setdefault(kind,v)
            print(json.dumps([k,t,ex]),file=f)
    stats={k:[n,programs[k]]for k,n in total.most_common()}
    (op.out/'endings.json').write_text(json.dumps(dict(cases=stats,examples=examples),indent=2)+'\n')
    print('Final expressions, cases/programs',stats)
    assert not set(total)-{'preserved','edges agree','unit expression','unit block expr','unit macro','agrees','agrees absent','value','never'}

if __name__=='__main__':main()
