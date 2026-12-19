"""Conservation test on the whole CP66 and CP67 releases.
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
skip={"id","before_dot","explain","brief","standalone","range","brief_range","qualifier","brief_qualifier",
      "scope_anchor","node","mark","role","column_hash"}
styles=("explain","brief")

def full(r):
    return r.get("standalone") or [r[s]for s in styles]

def without_adjustment(r):
    text=full(r)
    if r["fact"]["kind"]!="Relay" or "Rust uses Deref to coerce &String to &str. "not in text[0]:
        return text
    intro="Rust uses Deref to coerce &String to &str. "
    assert r["fact"]["mode"]["Lent"]["deref"] and text[0].count(intro)==1
    path,effect=text[0].split(intro)
    expected=("c" if path else "C")+"oercion from &String to &str via Deref. "
    assert text[1].startswith(path+expected),(path,text)
    short=text[1][len(path+expected):]
    assert short.startswith("Immutable reborrow of "),short
    return [path+effect,path+(short[0].lower()if path else short[0])+short[1:]]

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
    frozen["full"]=without_adjustment(r)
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
    order=assign(a,z,name)
    for i,j in order.items():
        x,y=a[i],z[j]
        assert all(x.get(k)==y.get(k)for k in ("role","mark","column_hash","node","before_dot")),(name,i,j)
        if full(x)!=full(y):
            assert full(x)==without_adjustment(y),(name,i,full(x),full(y))
            note("explicit String deref coercion",body=x['body'],occurrence=x['witness'],prior=i,current=j,
                 mark=x["mark"],old=full(x),new=full(y))
        if i!=j:
            note("reordered proof",mark=x['mark'],body=x['body'],occurrence=x['witness'],kind=x["fact"]["kind"],
                 prior=i,current=j,text=full(y))
        if x.get('before_dot')!=y.get('before_dot'):
            note("insert call",mark=x['mark'],old=x.get('before_dot'),new=y.get('before_dot'))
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
