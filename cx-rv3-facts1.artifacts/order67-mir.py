"""Compare browser order to separately dumped borrowck MIR. Candidate
proofs select occurrences but cannot certify the paths or the readings.
"""
import json,re,runpy,zlib,os,sys
from pathlib import Path
from collections import Counter,defaultdict
D=runpy.run_path(str(Path(__file__).with_name("nll65-trace.py")))
B=Path(os.environ["B"])

def fetch(x,tag):
    name=x['file']
    path=D['locate'](name,tag)
    b=next(t for t in map(json.loads,zlib.decompress(path.with_suffix(".rustc").read_bytes()).splitlines())if t['body']==x['body'])
    dump=D['load'](name)
    key=b["name"].replace("::","-")
    if key not in dump:
        key,=[k for k,source in dump.items() if k.endswith("-"+key.split("-")[-1])and D['reconcile'](b,name,source)]
    f=D['Dump'](dump[key])
    return b,f

def location(r):
    return D['bb'](re.search(r'bb\d+\[\d+\]',r['witness'])[0])
def label(at):
    return f"bb{at[0]}[{at[1]}]"

def successors(f):
    edges=defaultdict(list)
    for at,text in f.code.items():
        p,i=at
        if (p,i+1) in f.code:
            edges[at]=[(p,i+1)]
        elif ' -> 'in text:
            dest=text.rsplit(' -> ',1)[1].split('unwind')[0].split('imaginary')[0]
            edges[at]=[(int(k),0)for k in re.findall(r"\bbb(\d+)\b",dest)]
    return edges

def path(edges,start,stop,avoid=()):
    parents={start:None}
    queue=[start]
    for at in queue:
        if at==stop:
            cells=[]
            while at is not None:
                cells.append(at)
                at=parents[at]
            return cells[::-1]
        for v in edges[at]:
            if v not in parents and v not in avoid:
                parents[v]=at
                queue.append(v)
    return []

def same_visit(edges,start,stop):
    # Require every real normal predecessor chain to reach the input
    # before a merge from elsewhere, a cycle or a fresh function entry.
    pred=defaultdict(set)
    for at,targets in edges.items():
        for t in targets:pred[t].add(at)
    todo=[(stop,False)]
    done,active=set(),set()
    while todo:
        at,leaving=todo.pop()
        if at==start or at in done:continue
        if leaving:
            done.add(at)
            active.remove(at)
            continue
        if at==(0,0) or not pred[at] or at in active:return False
        active.add(at)
        todo.append((at,True))
        todo.extend((a,False)for a in pred[at])
    return True

def inspect(x,tag):
    b,f=fetch(x,tag)
    edges=successors(f)
    seq=x['records']
    ix=x['at']
    point=location(seq[ix])
    op=f.code[point]
    clauses=x['hits']
    (target,hit),=clauses
    assert hit['id']==x['mark'] and hit['hit']
    matched={}
    def show(at):
        s=f.code[at]
        matched[label(at)]=s
        return s
    show(point)
    before,after=[],[]
    string=False
    if x['category']=='question':
        question=seq[ix]['fact']['delivery']
        origin=question['origin']['Binding']
        kind=origin['mode']
        assert b['blocks'][point[0]]['lang']=='TryBranch'
        src=origin['place']['id']
        name=f"_{src['local']}"
        for field in src['projection']:
            assert field=='deref'
            name=f"(*{name})"
        read,=map(D['bb'],question['definitions'])
        scratch=f"_{question['input']['local']}"
        assert show(read)==f"{scratch} = {kind.lower()} {name};"
        assert path(edges,read,point) and D['bb'](question['read'])==point
        c=re.match(r"(_\d+) = <.+ as Try>::branch\((?:move|copy) "+scratch+r"\) -> ",op)
        assert c,op
        base=c[1]
        before=[j for j,r in enumerate(seq)if location(r)==read and r['fact']['kind']in ('Move','Consumed','Copy')]
        # Check both paths, even if e.g. the actual success is displayed
        # on a recipient, apart from this operand.
        branch,=edges[point]
        b0=branch[0]
        test,=[at for at in f.code if at[0]==b0 and f.code[at].startswith('switchInt(')]
        assert path(edges,point,test)
        show(test)
        values={}
        for n in ("Break","Continue"):
            options=[at for at,text in f.code.items()if f"({base} as {n}).0:"in text and path(edges,test,at)]
            at,=options
            values[n]=at
            show(at)
        for j,r in enumerate(seq):
            at=location(r)
            if j==ix or j in before or r["fact"]["kind"]=="CopyBehavior":continue
            ways=[n for n,v in values.items()if path(edges,v,at,(point,)) and same_visit(edges,v,at)]
            if j in x['after']:
                assert len(ways)==1 and ways[0]=="Break" and ">::from_residual("in show(at)
            if len(ways)==1:
                after.append(j)
                show(at)
        assert after,(x['file'],x['body'],values)
    else:
        fact=seq[ix]['fact']
        assert re.search(r" as Deref(?:Mut)?>::deref(?:_mut)?\(",op)
        kind="Lent"
        name=f"_{fact['passed']['local']}"
        dest=op.split(" = ")[0]
        reborrow,=[at for at,text in f.code.items()if text in (name+" = &(*"+dest+");",name+" = &mut (*"+dest+");")]
        assert path(edges,point,reborrow)
        show(reborrow)
        call,=[at for at,text in f.code.items()if re.search(r'\b(?:copy|move) '+name+r'\b',text)
               and re.search(r'\b'+re.escape(fact['receiver'])+r'(?:::[<].*[>])?\(',text)and path(edges,reborrow,at)]
        show(call)
        for j in x['after']:
            at=location(seq[j])
            assert show(at).startswith("drop(")and path(edges,call,at)and same_visit(edges,call,at)
            after.append(j)
        if source:=re.search(r"<String as Deref>::deref\(move (_\d+)\)",op):
            string=True
            typed=lambda local,ty:re.search(r"\blet (?:mut )?"+local+": "+re.escape(ty)+";",f.text)
            assert typed(dest,"&str") and typed(name,"&str")
            ref=source[1]
            end=point
            # One bounded chain. A direct shared borrow, or the
            # reborrow of a separately evaluated shared reference.
            for _ in range(2):
                assert typed(ref,"&std::string::String")
                step,=[k for k,v in f.code.items() if v.startswith(ref+" = ") and same_visit(edges,k,end)]
                text=show(step)
                if base:=re.fullmatch(ref+r" = &(_\d+);",text):
                    assert typed(base[1],"std::string::String")
                    assert all(f.code[location(seq[k])].startswith("drop("+base[1]+")") for k in after)
                    break
                ref=re.fullmatch(ref+r" = &\(\*(_\d+)\);",text)[1]
                end=step
            else:
                raise AssertionError((x['file'],op))
            if len(sys.argv)>2:
                for col in ("explain","brief"):
                    sentence=seq[ix][col]
                    assert "&String to &str" in sentence and sentence.index("Deref")<sentence.index("reborrow")
        for j,r in enumerate(seq):
            if r['fact']['kind']=='Consumed' and path(edges,location(r),point):
                before.append(j)
                show(location(r))
    positions=[]
    for s,col in enumerate(("explain","brief")):
        words=hit["words"][s]
        def offset(j):
            clause=seq[j][col]
            n=words.count(clause)
            # A temporary can be dropped on either edge, with two
            # identical explicit sentences. Require both after its use.
            if n!=1:
                assert n>0 and j in after and n==sum(seq[q][col]==clause for q in after)
            return words.index(clause)
        left=[offset(k)for k in before]
        right=[offset(k)for k in after]
        pos=offset(ix)
        positions.append(dict(left=left,at=pos,right=right,ordered=all(a<pos for a in left)and all(pos<z for z in right)))
    return dict(file=x['file'],body=x['body'],fn=b['name'],mark=x['mark'],target=target,hit=hit['hit'],
                operand=kind,at=label(point),mir=matched,string=string,words=hit['words'],positions=positions)

if __name__=='__main__':
    stats=Counter()
    tag=sys.argv[1]
    paths=set()
    for x in map(json.loads,open(B/(tag+"-order67.jsonl"))):
        if x['category']=="question"and x['shape'][0]!=["Binding"]:continue
        try:r=inspect(x,tag)
        except Exception as err:
            print(x['file'],x['body'],type(err).__name__,str(err)[:129],file=sys.stderr)
            stats['inconclusive']+=1
            continue
        paths.add(x['file'])
        stats['assessed']+=1
        stats[r['operand']]+=1
        stats['String -> str']+=r['string']
        stats['in order']+=sum(x['ordered']for x in r['positions'])
        print(json.dumps(r,ensure_ascii=False))
    print(stats,len(paths),file=sys.stderr)
    assert not stats['inconclusive']
    if len(sys.argv)>2:assert stats["assessed"] and stats['in order']==2*stats['assessed']
