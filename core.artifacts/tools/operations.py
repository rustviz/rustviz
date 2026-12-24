"""Independent insertion test for written operations.

Read the parsed AST, adding blocks parsed inside macro arguments during
expansion. Mark the boundary before each statement
and after it. Adjacent statements share a boundary, even on one line.
Track original source bytes as well as MIR locations. A copy that changes
the underlying sequence must be recorded separately, never used as proof.

Usage: operations.py DIRECTORY sources.json rv-plugin-driver [--only REGEX]
"""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from collections import Counter,defaultdict
import os,sys,gzip,tempfile,subprocess,time,re,json,bisect,argparse
tc=Path(os.environ['TC'])
env={k:v for k,v in os.environ.items()if not k.startswith(('RV3_','RUSTVIZ','PLUGIN_ARGS','RV_'))}
env.update(CARGO_PRIMARY_PACKAGE='1',PLUGIN_ARGS='{"write_to_cwd":false,"file":null}',
           RV3_STRICT='1',LD_LIBRARY_PATH=str(tc/'lib'),DYLD_LIBRARY_PATH=str(tc/'lib'))

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('out',type=Path)
parser.add_argument('files',type=Path)
parser.add_argument('driver',type=Path)
parser.add_argument('--only',default='.')
parser.add_argument('--cache',type=Path)
parser.add_argument('--storage',action='store_true')
args=parser.parse_args()
args.driver=args.driver.resolve()
files=json.loads(args.files.read_bytes())
keys=[k for k in sorted(files) if re.search(args.only,k)]
out=args.out
cache=args.cache or out/'marked'
out.mkdir(parents=True,exist_ok=True)
cache.mkdir(parents=True,exist_ok=True)
(out/'original').mkdir(exist_ok=True)

def compiler(method,text,*extra):
    with tempfile.TemporaryDirectory()as tmp:
        src=Path(tmp)/'source.rs'
        src.write_bytes(text)
        cmd=[str(args.driver),'--edition=2024','--crate-name=sample','--crate-type=lib',
             '--emit=metadata',*extra,f'--sysroot={tc}',f'--out-dir={tmp}',str(src)]
        r=subprocess.run(cmd,cwd=tmp,env=dict(env,CARGO_MANIFEST_DIR=tmp,RV3_BORDERS=method),
                         capture_output=True,timeout=90)
        return r

def compile_copy(method,text,*more):
        r=compiler(method,text,*more)
        if r.returncode:raise RuntimeError(method+' '+str(r.returncode)+' '+r.stderr.decode(errors='replace')[:500])
        return json.loads(r.stdout)

def pack(obj):
    return gzip.compress(json.dumps(obj,separators=(',',':')).encode(),compresslevel=1,mtime=0)

def census(blocks):
    before=defaultdict(list)
    for (a,b),statements in blocks:
        ops=[(span,k)for span,k in statements if k not in ('empty','item')]
        for i,((u,v),kind)in enumerate(ops):
            op=[a,b,u,v,kind]
            before[u].append(['before',op])
            if i+1<len(ops):
                before[ops[i+1][0][0]].append(['after',op])
            elif kind not in ('expression','macro','block expr'):
                before[b-1].append(['after',op])
        if not ops:before[b-1].append(['empty',[a,b,a,b,'empty']])
    return before

def mark(text,positions,code=b'let _ = 19065u32; '):
    chunks=[];prev=length=0
    inserted=[]
    for at in sorted(positions):
        assert 0<=at<len(text)
        chunks.append(text[prev:at])
        inserted.append([at+length,at+length+len(code),at])
        length+=len(code)
        chunks.append(code)
        prev=at
    chunks.append(text[prev:])
    return b''.join(chunks),inserted

def mapping(additions):
    starts=[a for a,b,c in additions]
    def lookup(pos):
        j=bisect.bisect_right(starts,pos)-1
        if j<0:return None,pos
        a,b,c=additions[j]
        if pos<b:return c,c
        return None,c+(pos-b)
    return lookup

def align(base,added,position,report=lambda *_:None,source=None):
    original=base['points']
    marked=added['points']
    cuts={}
    retained=[]
    for i,((a,b),k,uses,edges)in enumerate(marked):
        m,x=position(a)
        _,y=position(b)
        if m is not None and x==y:
            cuts[i]=m
        else:
            retained.append((i,[x,y],k,uses,edges))
    # A marker is a complete typed MIR sequence. A coincident source
    # coordinate, without the matching sequence, is not a marker.
    seq=defaultdict(list)
    for i,at in cuts.items():seq[at].append(marked[i][1:3])
    marker=[['Other',['Begin']],['Assign',['Store']],['Check',['Mention']],['Other',['Close']]]
    for at,body in seq.items():
        if not body or body!=marker*(len(body)//4):
            return {},['unexpected sequence',at,body]

    splits=len(retained)-len(original)
    separate={}
    if splits==1 or splits>1 and source is not None:
        # If two ways originally entered the head of a loop directly,
        # inserting a marker on just one requires its own outgoing jump.
        # Check that it is an unconditional, operand-free jump from the
        # last marker instruction to a shared successor and keep verifying
        # every original edge, including the one crossing the marker.
        from_marker={marked[i][3][0]:at for i,at in cuts.items() if len(marked[i][3])==1 and marked[i][1:3]==marker[-1]}
        gotos=set(added['gotos'])
        fanin=Counter(n for *_,edges in marked for n in edges)
        extra=[(n,from_marker[n]) for n,span,op,uses,edges in retained if
               n in from_marker and n in gotos and op=='Other' and not uses and
               len(edges)==1 and fanin[n]==1 and fanin[edges[0]]>1]
        if splits>1:
            # E.g. a Goto into the loop header may already have been
            # present in the original with precisely this span.
            extra=[(n,at) for n,at in extra if not any(
                q[0]==[position(b)[1] for b in marked[n][0]] for q in original)]
        if len(extra)==splits and len({at for n,at in extra})==splits:
            # Several branches can each require their own jump. Demand
            # independent proof of every split with one insertion alone
            # before checking the joint copy against the original.
            if splits>1:
                text,options=source
                for n,at in extra:
                    copy,edits=mark(text,[at])
                    rows=compile_copy('marked',copy,*options)
                    [row]=[r for r in rows if r['body']==base['body'] and r['name']==base['name']]
                    alone=base.copy()
                    reasons=[]
                    hits,error=align(alone,row,mapping(edits),lambda why,*_:reasons.append(why))
                    if error or reasons.count('edge split by marker')!=1 or set(hits)!={at}:
                        return {},['split not reproduced',at,error,reasons]
                    separate[at]=(hits[at],alone['outcomes'][at])
            for _ in extra:report('edge split by marker')
            cuts.update(extra)
            retained=[p for p in retained if p[0] not in cuts]
    if len(original)!=len(retained):return {},['different length' ,len(original),len(retained),len(cuts)]
    remap={}
    inverse={}
    def step(n):
        left=len(cuts)
        while n in cuts:
            if left==0:raise ValueError('cycle of marker instructions')
            left-=1
            succ=marked[n][3]
            if len(succ)!=1:raise ValueError('no unique exit from marker')
            n=succ[0]
        return n
    # Demand a bijection preserving entry, every labelled successor
    # (including back edges), instruction, operation and original byte.
    kept={n:[span,op,uses,edges] for n,span,op,uses,edges in retained}
    todo=[(0,step(0))]
    while todo:
        j,n=todo.pop()
        if j in inverse or n in remap:
            if inverse.get(j)!=n or remap.get(n)!=j:
                return {},['different edge',j,n,inverse.get(j),remap.get(n)]
            continue
        inverse[j]=n
        remap[n]=j
        x,y=original[j],kept[n]
        if x[:-1]!=y[:-1] or len(x[-1])!=len(y[-1]):
            return {},['different step',j,x,y]
        todo.extend((a,step(b))for a,b in zip(x[-1],y[-1]))
    if len(remap)!=len(original):raise ValueError('partial comparison')
    def follow(n):return remap[step(n)]
    hit=defaultdict(set)
    entered=defaultdict(set)
    outcomes=defaultdict(list)
    for n,u in cuts.items():hit[u].add(follow(n))
    for prev,q in [(-1,[None,None,None,[0]]),*kept.items()]:
        for side,n in enumerate(q[-1]):
            to=follow(n)
            while n in cuts:
                p=-1 if prev==-1 else remap[prev]
                entered[cuts[n],to].add(p)
                outcomes[cuts[n]].append([p,side,to])
                n=marked[n][-1][0]
    ins=defaultdict(set)
    ins[0].add(-1)
    for n,q in enumerate(original):
        for to in q[-1]:ins[to].add(n)
    for (i,n),parents in entered.items():
        assert parents and parents<=ins[n]
        if parents!=ins[n]:report('edge-specific marker',[base['name'],i,n,sorted(parents),sorted(ins[n])])
    base['entered']={u:sorted([p,t]for t in ids for p in entered[u,t]if p!=-1)for u,ids in hit.items()}
    if splits:
        base['outcomes']={u:sorted(steps) for u,steps in outcomes.items()}
    for at,want in separate.items():
        actual=(sorted(hit[at]),base['outcomes'][at])
        if actual!=want:return {},['split changed by other insertions',at,want,actual]
    return {u:sorted(ids)for u,ids in hit.items()},None

def compare(positions,hits,base,seen,not_compiled=None):
    # Pair each HIR entry with the enclosing AST statement in the
    # same written block. HIR drops parentheses and macro punctuation.
    # No instruction or selected destination is used for pairing.
    ast=defaultdict(list)
    for at,ops in positions.items():
        for side,(a,b,x,y,k)in ops:
            ast[a,b,side].append((x,y,at))
    proposed=defaultdict(list)
    paired=set()
    for body in base:
        name=body['name']
        for j,((a,b),left,right,points) in enumerate(body['cuts']):
            pair=[]
            if right:pair.append(('before',*right))
            if left:pair.append(('after',*left))
            if not pair:pair=[('empty',a,b)]
            at=set()
            for side,u,v in pair:
                ids=[i for x,y,i in ast[a,b,side] if x<=u and v<=y]
                if len(ids)==1:
                    at.update(ids)
                    paired.add((ids[0],side))
                elif side=='after' and not right and not ids:
                    seen('after tail',[a,b,left,points])
                else:seen('mispaired '+side,[a,b,left,right,points])
            if len(at)>1:seen('distinct neighbours',[a,b,left,right,points])
            for i in at:
                if points:
                    proposed[i].append([name,points])
                    expect=body['entered'].get(i,[])
                    ways=sorted(body['ops']['incoming'][j])
                    if ways!=expect:seen("wrong incoming edges",[name,i,expect,ways])
                    else:seen('edges agree')
    for at,ops in positions.items():
        for side,info in ops:
            if (at,side) not in paired:
                if not_compiled is not None:not_compiled.append((at,side,info))
                else:seen("no identity "+side,[at,info])
        expected=hits.get(at,[])
        actual=proposed.get(at,[])
        if actual==expected:
            seen('agrees' if expected else 'absent in both')
            continue
        kind='extra' if not expected else 'missing' if not actual else 'wrong'
        seen(kind+' point',[at,ops,expected,actual])

def one(k):
    path=Path(files[k])
    tally=Counter();notes={}
    def seen(kind,detail=None,n=1):
        if not n:return
        tally[kind]+=n
        if detail!=None:notes.setdefault(kind,detail)
    try:
        text=path.read_text(encoding='utf-8-sig').encode()
        entry=cache/(k+'.json.gz')
        old=json.loads(gzip.decompress(entry.read_bytes())) if entry.is_file() else {}
        if old and text.decode()!=old.get('source'):old={}
        syntax=old['syntax'] if old else compile_copy('syntax',text)
        positions=census(syntax)
        copy,additions=mark(text,positions)
        seen('source boundaries',n=len(positions))
        for at,ops in positions.items():
            for which,(a,b,u,v,op)in ops:seen(which)
        if old and copy.decode()==old.get('text'):tested=old['bodies']
        else:
            tested=compile_copy('marked',copy)
            entry.write_bytes(pack(dict(source=text.decode(),syntax=syntax,text=copy.decode(),bodies=tested)))
        base=compile_copy('table',text)
        lookup=mapping(additions)
        hits=defaultdict(list)
        unstable=[]
        by_id={b['body']:b for b in tested}
        if set(by_id)!={b['body'] for b in base}:seen('body set changed')
        for body in base:
            name=body['name']
            altered=by_id.get(body['body'])
            if altered is None or altered['name']!=name:
                seen('body changed',[name,altered and altered['name']]);continue
            found,err=align(body,altered,lookup,seen,(text,()))
            if err:
                seen(err[0],[name,*err[1:]])
                unstable.append([name,err])
                continue
            seen('body preserved')
            for at,points in found.items():
                if at not in positions:seen('unexpected marker',[name,at]);continue
                hits[at].append([name,points])
        missing=[]
        compare(positions,hits,base,seen,missing)
        if missing:
            # Parsed statements excluded from the compiled crate need
            # positive evidence too. Check the expanded AST, and require
            # the complete identity and marker proof in test mode.
            present={tuple(s) for s,_ in compile_copy('expanded',text)}
            testbase=compile_copy('table',text,'--test')
            added=compile_copy('marked',copy,'--test')
            testhits=defaultdict(list)
            assert {b['body'] for b in testbase}=={b['body'] for b in added}
            for body in testbase:
                other=next(t for t in added if t['body']==body['body'])
                assert body['name']==other['name']
                found,err=align(body,other,lookup,source=(text,('--test',)))
                if err:raise ValueError(str(err))
                for i,ps in found.items():testhits[i].append([body['name'],ps])
            def confirm(n,d=None):
                if n not in ('agrees','absent in both','after tail','edges agree'):
                    seen('test mode '+n,d)
            compare(positions,testhits,testbase,confirm)
            for i,side,info in missing:
                if tuple(info[:2]) not in present and i not in hits and i in testhits:
                    seen('test mode only '+side,[i,info,testhits[i]])
                else:seen('no identity '+side,[i,info])

        for at,ops in positions.items():
            if not hits.get(at):seen('no anchor',[at,ops])
            else:seen('matched marker')
        (out/'original'/(k+'.json.gz')).write_bytes(pack(dict(positions=positions,base=base,hits=hits,unstable=unstable)))
    except Exception as e:
        if args.storage:raise
        seen('failed '+type(e).__name__,str(e)[:600])
    return k,tally,notes

def main():
    total=Counter();freq=Counter();samples={}
    start=time.monotonic()
    with ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS']))as pool,(out/'counts.jsonl').open('w')as f:
        for i,(k,t,why)in enumerate(pool.map(one,keys),1):
            total.update(t);freq.update(t.keys())
            for name,issue in why.items():samples.setdefault(name,[k,issue])
            print(json.dumps([k,t,why]),file=f,flush=True)
            if i%500==0:print(i,round(time.monotonic()-start,1),dict(total),flush=True)
    stats={k:[n,freq[k]]for k,n in total.most_common()}
    (out/'summary.json').write_text(json.dumps(dict(files=len(keys),cases=stats,examples=samples),indent=2)+'\n')
    print(time.strftime('%FT%TZ',time.gmtime()),out.name,'marker checks',len(keys),'files, cases/programs',
          ', '.join(f'{k} {n}/{p}'for k,(n,p)in stats.items()))
    allowed={'before','after','empty','source boundaries','body preserved','agrees','absent in both',
             'after tail','no anchor','matched marker','edge split by marker','edge-specific marker','test mode only before','test mode only after','edges agree'}
    assert not set(total)-allowed
    assert total['matched marker']==total['agrees']
    assert total['no anchor']==total['absent in both']
    assert total['agrees']+total['absent in both']==total['source boundaries']
if __name__=='__main__':main()
