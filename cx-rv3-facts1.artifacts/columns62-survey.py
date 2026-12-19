from observe_case import rb,base,Body,pointer_targets
from rv3_inventory import runtime_place
from pathlib import Path
import csv,os,sys,json,collections,re,functools
data=collections.defaultdict(list)
for q in csv.DictReader(open(base/(sys.argv[2]+"-yield.tsv")),delimiter="\t"):
    if q["group"]=="bu":data[q["program"]].append(q)
v=base/sys.argv[1]
ct=collections.Counter()
for f,entries in data.items():
    d=rb.Drawing(v,v/(f+".z"))
    ts=list(pointer_targets(d))
    @functools.cache
    def body(h):return Body(d,d.bodies[h],ts)
    for q in entries:
        b=body(int(q["body"]))
        ix=int(q["event"])
        n=b.events[ix] if ix<len(b.events) else None
        l=int(q["line"])
        if n and "place" in n:
            place=runtime_place(b.raw,n) if n["k"]=="RuntimeDrop" else n["place"]
            assert place["local"]==l,(n,q)
        name=b.root(l)
        keys=[k for k in d.bindings.get(name,()) if k.body==b.body and k.local==l]
        ct["total"]+=1
        if len(keys)!=1:
            ct["no unique binding"]+=1
            continue
        key,=keys
        own=(b.body,key.start,key.stop)
        uses=[u for u in d.hir["use"] if u[4:7]==own]
        blocks=[z[:4] for z in d.hir["block"] if z[0]<=key.start<key.stop<=z[1]]
        legs=[(k[1],z[2],z[3]) for k,z in d.legs.items() if k[0]==b.owner and (z[0]<=key.start<key.stop<=z[1] or z[8]<=key.start<key.stop<=z[9])]
        cols=[h for h,label in d.columns.items() if re.fullmatch(re.escape(name)+r"[₀-₉]*",label)]
        cl=[]
        var=b.v[l]
        for h in cols:
            where=[(u[2],u[3]) for u in uses if u[:2] in d.tokens[h]]
            how=[]
            if key in d.declared[h]:how.append("decl")
            if (key.start,key.stop) in d.tokens[h]:how.append("definition")
            if d.loop_declarations.get((h,key.line))==key:how.append("loop")
            if where:how.append("use")
            if d.chosen.get(h)==key:how.append("chosen")
            values=[]
            for i,m in enumerate(d.marks):
                if m.handle==h and m.role=="dot" and (not m.binding or m.binding.body==b.body):
                    values.append([m.line,m.lane,m.binding and m.binding.local,bool(m.hit),m.words[0][:130],m.id])
            if values:cl.append([h,how,where,values])
        row=q["local"]
        kind=q["kind"]
        site=b.site(ix) if n else None
        candidates=[x[0] for x in cl if x[1]]
        how=sorted({rule for h,rules,_,_ in cl for rule in rules})
        ct[tuple(how)]+=1
        if not candidates and len(cl)==1:ct["one no tokens"]+=1
        out=dict(file=f,body=b.body,index=ix,kind=kind,row=row,local=l,name=name,key=key.__dict__,columns=cl,
             ncols=len(cols),nkeys=len(d.bindings[name]),pattern=var.get("pattern"),uses=uses,site=site,
             blocks=blocks,legs=legs,how=how,definitions=[v for v in d.hir['definition'] if v[4]==b.body and v[:2]==own[1:]],
             equivalent=len(d.equivalent[own]))
        print(json.dumps(out,ensure_ascii=False))
print(len(data),ct,file=sys.stderr)
