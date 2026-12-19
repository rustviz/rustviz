"""Exhaustive comparison of the array change with the CP68 render."""
from read import files, get, Path, os, sys, ET, json
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import re

before, after = sys.argv[1:3]
B = Path(os.environ["RUNDIR"]) / "big"
name = "scope_drop_review.rs.z"
mark = "a@b12_p2@L25-26:line:full_privilege"
long = "a[0] through a[64] were moved out. You can’t use a as a whole."
short = "a[0] through a[64] moved out. No whole use of a."
newid = 193
def shift(n):
    if isinstance(n, str) and n.isdecimal():
        return str(shift(int(n)))
    return n + int(n >= newid) if isinstance(n, int) else n

def proof(r):
    for k in ("id", "scope_anchor", "before_dot"):
        if k in r:
            r[k] = shift(r[k])
    if r["fact"]["kind"] == "Caption" and (q := r["fact"]["label"].get("Related")):
        orig = q["original"]
        q["original"] = shift(orig)
        r["evidence"] = re.sub(r"proof "+str(orig)+r"\b", "proof "+str(shift(orig)), r["evidence"])

def check_insertion(p, q):
    r = q["audit"]["records"].pop(newid)
    assert (r["panel"],r["mark"], r["id"], r["node"], r["explain"], r["brief"]) == (
        "timeline",mark,newid,274,long,short)
    assert r["body"] == 12 and r["fact"]["kind"] == "Access"
    print("verified",r["body"],r["mark"],r["witness"],r["explain"],r["brief"],flush=True)
    for record in p["audit"]["records"]:
        proof(record)
    for fields in ("obligations","components"):
        for item in p["audit"][fields]:
            if "proof" in item:
                item["proof"] = shift(item["proof"])
    gaps = p["audit"]["gaps"]
    gaps.remove(dict(panel="timeline",node=274,reason="word limit"))
    gaps.remove(dict(panel="timeline",node=274,mark=mark,role="line",reason="no distinct proof",questions=None))
    modified = 0
    for x,y in zip(*(ET.fromstring(d["timeline_panel"]).iter() for d in (p,q)), strict=True):
        assert (x.tag,x.text,x.tail) == (y.tag,y.text,y.tail)
        attrs = dict(x.attrib)
        if x.get("data-rv-id") == mark:
            assert x.get("class") == "" and not x.get("data-tooltip-text")
            attrs.update({"class":"tooltip-trigger","data-tooltip-text":long,"data-tooltip-brief":short,
                          "data-rv-proofs":"193:0-64:0-48"})
            modified += 1
        else:
            if "data-rv-proofs" in attrs:
                attrs["data-rv-proofs"] = re.sub(r"(?<!\S)(\d+):", lambda m:str(shift(int(m[1])))+":", attrs["data-rv-proofs"])
            if "data-rv-before" in attrs:
                attrs["data-rv-before"] = str(shift(int(attrs["data-rv-before"])))
        assert attrs == y.attrib, (x.get("data-rv-id"), attrs, y.attrib)
    assert modified == 1

def stable(value):
    return re.sub(r"\buser_code\[[0-9a-f]{4}\]", "user_code", json.dumps(value,sort_keys=True))

def check(job):
    prefix,fn = job
    count = Counter(files=1)
    old,new = tags = [prefix+t for t in (before,after)]
    paths = [B/t/fn for t in tags]
    for ext in (".map",".rustc"):
        a,b = [path.with_suffix(ext).read_bytes() for path in paths]
        assert a == b,(fn,ext)
    p,q = [get(f) for f in paths]
    assert p["height"] == q["height"] and p["code_panel"] == q["code_panel"],fn
    if p["timeline_panel"] != q["timeline_panel"]:
        print("changed",prefix,fn,flush=True)
        assert str(fn) == name and not prefix
        check_insertion(p,q)
        count["restored"] += 1
    for k in p["audit"].keys() | q["audit"].keys():
        u,v = p["audit"][k], q["audit"][k]
        if u == v:
            continue
        assert k in ("records","unproved") and stable(u)==stable(v), (fn,k)
        count["user crate hash only "+k]+=1
    count["unchanged proofs"] += len(p["audit"]["records"])
    if "view" in sys.argv[3:]:
        from hashlib import sha256
        hits = [get(B/("hit-"+t)/fn) for t in tags]
        assert hits[0]["helperHash"] == hits[1]["helperHash"]
        for v,f in zip(hits,[p,q]):
            assert v["hash"] == sha256(f["timeline_panel"].encode()).hexdigest(),fn
        a,z = [obj["list"] for obj in hits]
        if count["restored"]:
            one, = [x for x in z if x[1]["id"] == mark]
            assert one[1].get("hit") and one[1]["words"] == [long,short],one
            print("hover",one,flush=True)
            z.remove(one)
        assert a == z, fn
        count["unchanged targets"] += len(a)
        count["unchanged reached"] += sum(bool(x.get("hit")) for i,x in a)
    if "off" in sys.argv[3:]:
        a,z = [get(B/("off-"+t)/fn) for t in tags]
        assert a == z,(fn,"default")
        count["same default"] += 1
    return count

if __name__=="__main__":
    todo=[]
    for prefix in ("","examples-","generated-"):
        a,b = [[p.relative_to(B/(prefix+t)) for p in files(prefix+t)]for t in (before,after)]
        if "partial" in sys.argv[3:]:
            selected = set(b)
            a = [f for f in a if f in selected]
        assert a==b,(prefix,len(a),len(b))
        todo.extend((prefix,f)for f in a)
    total=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        for item in pool.map(check,todo,chunksize=5):
            total.update(item)
    print("total",total)
    assert total["restored"]==1 and (total["files"]==6160 or "partial" in sys.argv[3:])
