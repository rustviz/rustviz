"""Independently read rustc's printed loan index (when present), issuing
assignment, inferred region, and release. Product rows choose the candidates.
No row in this diagnostic awards a coverage credit.
"""
from nll65 import *
from read import get
from collections import Counter
from functools import lru_cache

def locate(name,tag):
    f=[B/(prefix+tag)/(name+".z")for prefix in ("","examples-","generated-")]
    p,=[v for v in f if v.exists()]
    return p

def bb(x):
    p=re.fullmatch(r"bb(\d+)\[(\d+)\]",x)
    return tuple(map(int,p.groups()))

def instructions(text):
    block=None
    code={}
    for line in text.splitlines():
        if m:=re.fullmatch(r"    bb(\d+)(?: \(cleanup\))?: \{",line):
            block,j=int(m[1]),0
        elif line=="    }":
            block=None
        elif block is not None and re.match(r"^        \S",line):
            item=line.split("//",1)[0].strip()
            if item:
                code[block,j]=item
                j+=1
    return code

class Dump:
    def __init__(self,text):
        self.text=text
        self.code=instructions(text)
        self.loans={int(i):(bb(loc),int(r))for i,loc,r in
            re.findall(r"^\| bw(\d+): issued at (bb\d+\[\d+\]) in '\?(\d+)$",text,re.M)}
        self.values={int(i):row for i,row in re.findall(r"^\| '\?(\d+) \| U\d+ \| \{(.*)\}$",text,re.M)}
    def includes(self,reg,q):
        row=self.values.get(reg,"")
        return any(int(b)==q[0]and int(a)<=q[1]<=int(z or a)
            for b,a,z in re.findall(r"bb(\d+)\[(\d+)(?:\.\.=(\d+))?\]",row))

def reconcile(raw,name,txt):
    # Impl numbers inside the dump are local to rustc. Match the
    # method and the defining span of a parameter's debug declaration.
    data=source(name).read_bytes()
    def pos(k):
        text=data[:k].decode()
        return str(1+text.count("\n"))+":"+str(1+len(text.rsplit("\n",1)[-1]))
    for v in raw["vars"]:
        if not v["arg"]:continue
        for q in v["names"]:
            start,end=q["source"]["span"]
            evidence=f":{pos(start)}: {pos(end)}"
            local=q["place"]["local"]
            if any(f"debug {q['name']} => _{local};"in line and line.rstrip().endswith(evidence)
                   for line in txt.splitlines()):
                return (q["name"],evidence)
def inspect(item,proofs,compiler,dumps):
    name,owner,loan=item["file"],item["body"],item["loan"]
    reg=loan["region"]
    at=bb(loan["issue"])
    bw=loan["index"]
    source=loan["source"]["id"]["local"]
    raw=compiler[owner]
    key=raw["name"].replace("::","-")
    z=dict(file=name,body=owner,method=key,label=item["marks"][0],region=reg,index=bw,start=at)
    end=[p for p in proofs[item["marks"][1]]if p["body"]==owner and p["fact"]["kind"]=="End"and p["fact"]["loan"]==loan]
    if len(end)!=1:
        return z,"ambiguous end"
    where=end[0]["witness"]
    z["release"]=where
    z["words"]=end[0]["explain"]
    if key not in dumps:
        candidates=[]
        for k,f in dumps.items():
            if k.endswith("-"+key.split("-")[-1]):
                evidence=reconcile(raw,name,f.text if isinstance(f,Dump)else f)
                if evidence:candidates.append((k,evidence))
        if len(candidates)==1:
            key,z["owner evidence"]=candidates[0]
            z["dump"]=key
    if key not in dumps:
        z["names"]=list(dumps)[:12]
        return z,"owner"
    f=dumps[key]
    if not isinstance(f,Dump):f=dumps[key]=Dump(f)
    ops=[e for e in raw["events"]if e["k"]in ("Borrow","Reservation")and tuple(e["at"])==at and e["loan"]==bw and e["region"]==reg]
    z["op"]=f.code.get(at)
    if len(ops)!=1:
        return z,"export"
    q=ops[0]
    store=q["store"]["local"]
    z["from"]=q["place"]
    z["into"]=store
    if bw is not None:
        if f.loans.get(bw)!=(at,reg):return z,"issuer"
        z["nll"]=f"bw{bw}: issued at bb{at[0]}[{at[1]}] in '?{reg}"
    op=z["op"]
    if (not op or not op.startswith(f"_{store} = &") or not re.search(rf"_{source}\b",op)
        or q["place"]["local"]!=source):
        return z,"instruction"
    edge=re.search(r"Edge\((bb\d+\[\d+\]), (bb\d+\[\d+\])\)",where)
    if not edge:return z,"point"
    a,target=map(bb,edge.groups())
    z["through"]=f.code.get(a)
    z["after"]=f.code.get(target)
    if not z["through"]or not z["after"]:return z,"absent code"
    if target!=(a[0],a[1]+1)and not (target[1]==0 and re.search(rf"\bbb{target[0]}\b",z["through"])):
        return z,"edge"
    h,l,r=f.includes(reg,at),f.includes(reg,a),f.includes(reg,target)
    z["live"]=(h,l,r)
    if (h,l,r)==(True,True,True):
        # A new reference written into the place can kill the
        # previous loan before its NLL region ends. Keep these
        # separate and require a real kill with that exact subject.
        z["exits"]=[s for s,k in raw["region_exits"]if k==bw]
        t=[e for e in raw["events"]if e["k"]=="LoanEnd" and e["loan"]==bw
           and e["place"]==q["place"] and tuple(e["at"])==a and tuple(e["successor"])==target]
        w=[e for e in raw["events"]if e["k"]=="Assignment"and tuple(e["at"])==a and
           e["place"]["local"]==source and e["place"]["projection"]+["deref"]==q["place"]["projection"]]
        fields=q["place"]["projection"][:-1]
        left="_"+str(source)
        for v in fields:
            if not isinstance(v,dict) or "field"not in v:return z,"unread projection"
            left="("+left+"."+str(v["field"])+": "
        if (len(t)!=1 or len(w)!=1 or " = move " not in z["through"]
                or not z["through"].startswith(left) or list(target) in z["exits"]
                or not z["exits"] or not all(not f.includes(reg,p)for p in z["exits"])
                or "ends tracking"not in z["words"]or "lifetime continues"not in z["words"]):
            return z,"unproved overwrite"
        if q["k"]=="Reservation":
            activation=tuple(raw["loans"][bw]["activate"])
            z["activation"]=f.code.get(activation)
            if (not f.includes(reg,activation) or f"move _{store}"not in z["activation"]):
                return z,"lost reservation"
        return z,"write kill, region continues"
    if (h,l,r)!=(True,True,False):
        return z,"region"
    return z,"indexed NLL"if bw is not None else"region only"

def sample(job):
    name,rows=job
    p=locate(name,sys.argv[1])
    compiler={r['body']:r for r in map(json.loads,zlib.decompress(p.with_suffix(".rustc").read_bytes()).splitlines())}
    proofs=defaultdict(list)
    for q in get(p)["audit"]["records"]:proofs[q["mark"]].append(q)
    dumps=load(name)
    result=[]
    for x in rows:
        z,verdict=inspect(x,proofs,compiler,dumps)
        result.append(dict(verdict=verdict,**z))
    return result

if __name__=='__main__':
    rows=defaultdict(list)
    for x in map(json.loads,open(B/sys.argv[2])):
        rows[x["file"]].append(x)
    counts=Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS',3)))as p:
        for seq in p.map(sample,rows.items(),chunksize=7):
            for row in seq:
                counts[row["verdict"]]+=1
                print(json.dumps(row,ensure_ascii=False))
    print(len(rows),sum(counts.values()),counts,file=sys.stderr)
