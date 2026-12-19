"""Conservation test on the whole CP67 and CP68 releases.
Compare compiler export and sealed facts including full qualifications in
both styles. Record moved occurrences, changed numbering, physical mark
text, corresponding browser hits and the producer's separate census.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import hashlib,re
B=Path(os.environ['B'])
tag0,tag1=sys.argv[1:3]
skip={"label","id","before_dot","explain","brief","standalone","range","brief_range","qualifier","brief_qualifier",
      "scope_anchor","node","mark","role","column_hash"}
styles=("explain","brief")

def full(r):
    return r.get("standalone") or [r[s]for s in styles]

def identity(r):
    frozen={k:v for k,v in r.items()if k not in skip}
    # The user crate disambiguator varies with the temporary source path.
    for field in ("evidence","expansion"):
        if field in frozen and frozen[field]:
            raw=json.dumps(frozen[field],sort_keys=True)
            frozen[field]=re.sub(r"\buser_code\[[0-9a-f]{4}\]","user_code",raw)
    if r["fact"]["kind"]=="Caption" and "Related" in r["fact"]["label"]:
        related=r["fact"]["label"]["Related"]
        frozen["fact"]=dict(kind="Caption",label=dict(Related=dict(related,original="see permutation check")))
        if isinstance(r["evidence"],str):
            frozen["evidence"]=re.sub(r"proof "+str(related["original"])+r"\b","proof (same original)",r["evidence"])

    return json.dumps(frozen,ensure_ascii=False,sort_keys=True)

def assign(a,z,name):
    assert len(a)==len(z),name
    moved={}
    waiting=defaultdict(list)
    needs=[]
    for i,(x,y)in enumerate(zip(a,z,strict=True)):
        assert x['id']==i==y['id'],name
        if x==y:
            continue
        if x["fact"]==y["fact"] and x["witness"]==y["witness"] and identity(x)==identity(y):
            moved[i]=i
            continue
        waiting[identity(x)].append(i)
        needs.append(i)
    for j in needs:
        cx=identity(z[j])
        candidates=waiting[cx]
        if len(candidates)!=1:
            peer=next((x for x in a if x['fact']==z[j]['fact']and x['body']==z[j]['body']and x['witness']==z[j]['witness']),{})
            raise AssertionError((name,j,candidates,z[j]["mark"],full(z[j]),peer and full(peer),
                         [k for k in set(z[j])|set(peer) if peer.get(k)!=z[j].get(k)]))
        moved[candidates.pop()]=j
    assert all(not rest for rest in waiting.values()),name
    for x in a:
        if x["fact"]["kind"]=="Caption"and "Related"in x["fact"]["label"]:
            y=z[moved.get(x['id'],x['id'])]
            ref=x["fact"]["label"]["Related"]["original"]
            assert moved.get(ref,ref)==y["fact"]["label"]["Related"]["original"],(name,x['id'],ref)
    return moved

def qualified(a,z,name,note):
    """Check the new condition before comparing the rest of each proof.

    Require exactly the same source fact with a previously unspecified
    path. A related note must refer to that same fact. The only possible
    insertion is a separately witnessed non-Copy qualification.
    """
    from qualified68 import certify
    certified={}
    positions={}
    aligned=[]
    for j,y in enumerate(z):
        assert y['id']==j
        cue=y.get("cue")
        if cue and "CallTest" in str(cue) and "::" in str(cue):
            p=certify(name,y,tag1)
            h=p['heading']
            certified[j]=h
            note('qualified call',current=j,**{k:v for k,v in p.items()if k!='program'})
            if p["kind"]=="CopyBehavior":
                assert not p["copy_type"] and p["move"] is not None
                note('added non-Copy explanation',current=j,mark=y['mark'],body=y['body'],
                     occurrence=y['witness'],new=full(y),mir=p['mir'],source_place=y["fact"]["subject"])
                continue
        positions[j]=len(aligned)
        aligned.append(y)
    inverse={k:j for j,k in positions.items()}
    assert len(inverse)==len(a),(name,len(a),len(inverse))
    projected=[]
    for u,y in enumerate(aligned):
        j=inverse[u]
        q=dict(y,id=u)
        if j in certified:
            # An old Route must already refer to precisely this edge.
            prior=[x for x in a if x['fact']==y['fact'] and x['body']==y['body']
                   and x['witness']==y['witness'] and x['arm']==y['arm'] and x['mark']==y['mark']]
            x,=prior
            assert x["cue"] in (None,dict(Route=dict(choices=[y["arm"].split(" -> ")])))
            q['cue']=x["cue"]
        if y["fact"]["kind"]=="Caption"and "Related"in y["fact"]["label"]:
            related=y["fact"]["label"]["Related"]
            k=related["original"]
            older=dict(related,original=positions[k])
            if k in certified:
                h=certified[k]
                assert all(related[s].startswith(h) for s in styles)
                for s in styles:older[s]="On this path, "+related[s][len(h):]
                certified[j]=h
                note("qualified caption",current=j,mark=y['mark'],body=y['body'],
                     occurrence=y["witness"],original=k,heading=h)
            q["fact"]=dict(kind="Caption",label=dict(Related=older))
            q["evidence"]=re.sub(r"proof "+str(k)+r"\b","proof "+str(positions[k]),y["evidence"])
        projected.append(q)
    old=assign(a,projected,name)
    result={i:inverse[old.get(i,i)] for i in range(len(a))}
    for i,j in result.items():
        if j not in certified:continue
        x,y=a[i],z[j]
        h=certified[j]
        if all(s.startswith("On this path, ")for s in full(x)):
            assert [h+s[len("On this path, "):]for s in full(x)]==full(y),(name,i,full(x),full(y))
        else:
            assert x["cue"] is None and x["label"] is None and x["fact"]["kind"]=="StorageEnd"
            assert all(" on return at L" in s for s in full(x))
            assert [h+s for s in full(x)]==full(y),(name,i,full(x),full(y))
    return result


def insertion_change(old, now, call, z, name):
    """The inserted call and release remain the same loan. If the old
    insertion preceded a return, require the new point to be exactly
    the read issuing that loan immediately before the same release.
    """
    import runpy
    D = runpy.run_path(str(Path(__file__).with_name("order67-mir.py")))
    assert len(old)==len(now)==2 and now[1]==old[1]<0 and old[0]==now[0]+1>0,(name,old,now)
    last, end = z[now[0]], z[old[0]]
    assert call["fact"]["kind"]=="Borrow" and call["role"]=="call"
    assert last["fact"]["kind"]=="LastUse" and end["fact"]["kind"]=="End"
    assert last["mark"]==end["mark"] and last["role"]==end["role"]=="dot"
    assert last["body"]==end["body"]==call["body"]
    loan = call["fact"]["loan"]
    assert end["fact"]["loan"]==loan and loan["kind"]=="Shared"
    local = loan["source"]["id"]["local"]
    assert loan["source"]["id"]["projection"]==["deref"]
    assert last["fact"]["holder"]["id"]==dict(local=local,projection=[])
    assert last["witness"]==call["witness"]=="Point(At("+loan["issue"]+"))"
    b,f=D["fetch"](dict(file=name,body=call["body"]),tag1)
    at=D["location"](call)
    to=D["location"](end)
    assert to==(at[0],at[1]+1)
    arg=re.fullmatch(r"(_\d+) = &\(\*_"+str(local)+r"\);",f.code[at])
    assert arg and ("(move "+arg[1]+") -> ") in f.code[to],(name,f.code[at],f.code[to])
    dest,=D["successors"](f)[to]
    assert end["witness"]==f"Edge({D['label'](to)}, {D['label'](dest)})"
    return dict(body=call["body"],anchor=last["mark"],issue=loan["issue"],exit=end["witness"],
                mir={D["label"](pt):f.code[pt] for pt in (at,to)})

def run(job):
    prefix,path,view=job
    name=str(path)[:-2]
    suite=prefix.rstrip('-') or (path.parts[0] if path.parts[0]in ("book","combos")else"corpus")
    old,new=[prefix+tag for tag in (tag0,tag1)]
    paths=[B/tag/path for tag in (old,new)]
    assert paths[0].with_suffix(".rustc").read_bytes()==paths[1].with_suffix(".rustc").read_bytes(),name
    l,r=panels=[get(p)for p in paths]
    assert l["height"]==r["height"] and l['code_panel']==r['code_panel'],name
    a,z=[p['audit']['records']for p in panels]
    cnt=Counter(files=1,proofs=len(a))
    changes=[]
    def note(k,**kw):
        changes.append(dict(program=name,suite=suite,reason=k,**kw))
        cnt[k]+=1
    if "calls" in sys.argv[3:] and any(q['cue'] and 'CallTest' in str(q['cue']) and '::' in str(q['cue']) for q in z):
        order=qualified(a,z,name,note)
    else:
        order=assign(a,z,name)
    for i,j in order.items():
        x,y=a[i],z[j]
        assert all(x.get(k)==y.get(k)for k in ("role","mark","column_hash","node")),(name,i,j)
        if x['label'] != y['label']:
            assert all(not q["label"] or all(s.startswith(q["label"]) for s in full(q)) for q in (x,y)),(name,i,x["label"],y["label"],full(x),full(y))
            note("changed path label", mark=x["mark"], body=x["body"], prior=i, current=j,
                occurrence=x["witness"],old=x["label"],new=y["label"])
        if full(x)!=full(y):
            note("different standalone",body=x['body'],occurrence=x['witness'],prior=i,current=j,
                 mark=x["mark"],old=full(x),new=full(y),kind=y["fact"]["kind"])
        if i!=j:
            note("reordered proof",mark=x['mark'],body=x['body'],occurrence=x['witness'],kind=x["fact"]["kind"],
                 prior=i,current=j,text=full(y))
        if 'visit-order' in sys.argv[3:] and (x.get('before_dot') or y.get('before_dot')):
            from transfer70 import placement
            placement(a,z,order,i,j,name,note)
        elif x.get('before_dot')!=y.get('before_dot'):
            prev=x.get("before_dot")
            now=y.get("before_dot")
            assert prev and now,(name,i,j,prev,now)
            prev_ids=list(map(int,str(prev).split()))
            now_ids=list(map(int,str(now).split()))
            same=[order.get(u,u) for u in prev_ids]
            if same==now_ids:
                note("same insertion proof renumbered",mark=x['mark'],old=prev,new=now)
            else:
                proof=insertion_change(same,now_ids,y,z,name)
                note("call before last use and release",mark=x["mark"],old=prev,new=now,**proof)
        if full(x)==full(y) and any(x[s]!=y[s]for s in styles):
            note("same full meaning, shifted heading",mark=x['mark'],prior=i,current=j,
                 old=[x[s]for s in styles],new=[y[s]for s in styles],standalone=full(y))
    for k in ('components','obligations'):
        for x,y in zip(l['audit'][k],r['audit'][k],strict=True):
            cnt[k]+=1
            if x==y and not order:continue
            if x==y and not isinstance(x,dict):continue
            assert {s:v for s,v in x.items()if s not in ("proof","disposition")}=={
                    s:v for s,v in y.items()if s not in ("proof","disposition")},(name,k,x,y)
            i=x.get('proof')
            if order.get(i,i)!=y.get('proof') or x.get("disposition")!=y.get("disposition"):
                note("producer "+k,old=x,new=y,physical=order.get(i,i))
    for k in l['audit']:
        if k not in ('records','components','obligations') and l['audit'][k]!=r['audit'][k]:
            def stable(obj):
                return re.sub(r"\buser_code\[[0-9a-f]{4}\]", "user_code",json.dumps(obj,sort_keys=True))
            if k=="unproved" and stable(l['audit'][k])==stable(r['audit'][k]):
                cnt["user crate hash only in unproved"]+=1
            else:
                note("other audit "+k,old=l['audit'][k],new=r['audit'][k])
    if l['timeline_panel']!=r['timeline_panel']:
        cnt['changed panel']+=1
        keys={"data-rv-before","data-rv-proofs","data-tooltip-text","data-tooltip-brief"}
        for p,q in zip(*[ET.fromstring(d["timeline_panel"]).iter()for d in panels],strict=True):
            assert (p.tag,p.text,p.tail)==(q.tag,q.text,q.tail),(name,p.tag)
            delta={k:[p.get(k),q.get(k)]for k in set(p.attrib)|set(q.attrib) if p.get(k)!=q.get(k)}
            assert not (set(delta)-keys),(name,p.get("data-rv-id"),list(delta))
            if delta:
                assert p.get("data-rv-id") and all(all(pair)or k=="data-rv-before"for k,pair in delta.items())
                note("raw tooltip or plan",mark=p.get("data-rv-id"),delta=delta)
    if view:
        hits=[]
        for tag,d in zip((old,new),panels):
            v=get(B/("hit-"+tag)/path)
            assert v["hash"]==hashlib.sha256(d["timeline_panel"].encode()).hexdigest()
            if 'visit-order' in sys.argv[3:]:
                from transfer70 import check_helper
                check_helper(v, tag==old)
            hits.append(v["list"])
        for (i,x),(j,y)in zip(*hits,strict=True):
            assert i==j and x["id"]==y["id"],(name,i,j)
            cnt["paired targets"]+=1
            if x.get("hit"):cnt["paired hits"]+=1
            if x==y:continue
            assert bool(x.get("hit"))==bool(y.get("hit")) and all(y["words"]),(name,i,x,y)
            note("reading"if x.get("hit")else"hidden text",mark=x['id'],target=i,old=x,new=y)
    if changes:cnt["changed"]+=1
    return suite,cnt,changes

if __name__=="__main__":
    jobs=[]
    short=len(sys.argv)>3 and sys.argv[3]=='normal'
    for prefix in ([''] if short else ['','examples-','generated-']):
        a,z=[[p.relative_to(B/(prefix+t)) for p in files(prefix+t)]for t in (tag0,tag1)]
        assert a==z and a
        jobs.extend((prefix,p,not short)for p in a)
    counts=defaultdict(Counter)
    with ProcessPoolExecutor(int(os.getenv("JOBS",4)))as pool:
        for suite,c,rows in pool.map(run,jobs,chunksize=3):
            counts[suite].update(c)
            for row in rows:print(json.dumps(row,ensure_ascii=False))
    for suite,totals in sorted(counts.items()):print(suite,totals,file=sys.stderr)
