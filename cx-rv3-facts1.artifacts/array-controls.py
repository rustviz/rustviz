"""Challenge the M5 checker on real SVGs with internally consistent logs.
Requires the preceding attachment run and its HIR cache.
"""
from read import *
import hashlib, subprocess, tempfile
from types import SimpleNamespace
sys.path.insert(0,"scripts")
import rv3_attachments as at

R=Path(os.environ["RUNDIR"])
B=R/"big"
at.args=SimpleNamespace(tests=Path("rustviz-plugin/tests"),work=B/"inspect",combos=R/"dirs/task/ref/combos/programs",generated=B/"generated",examples=B/"examples")
at.driver_version=hashlib.sha256(Path("scripts/rv3_attachment_hir.rs").read_bytes()).digest()
at.sysroot=subprocess.check_output(["rustc","--print","sysroot"],text=True).strip()
tag=sys.argv[1]
stats=collections.Counter()
guard="combos/guard_with_slice_pattern_array_move.rs"
split="combos/or_pat_slice_pat_partial_array_move.rs"
direct="generated/m5.rs"
paths={name:B/("examples-"+tag if name==direct else tag)/(name+".z")for name in (guard,split,direct)}

def verify(name,mark,edit):
    data=get(paths[name])
    bodies=list(map(json.loads,zlib.decompress(paths[name].with_suffix(".rustc").read_bytes()).splitlines()))
    doc=ET.fromstring(data["timeline_panel"])
    n,=[n for n in doc.iter() if n.get("data-rv-id")==mark]
    x,=[x for x in data["audit"]["records"] if x["mark"]==mark]
    assert x['fact']['kind']=='Access'
    assert n.get('data-rv-proofs')==f"{x['id']}:0-{x['range'][1]}:0-{x['brief_range'][1]}"
    r,=[r for r in bodies if r["body"]==x["body"]]
    label=edit(x,n,r)
    data["timeline_panel"]=ET.tostring(doc,encoding="unicode")
    with tempfile.TemporaryDirectory(dir=B) as temp:
        out=Path(temp)/paths[name].name
        out.write_bytes(zlib.compress(json.dumps(data).encode()))
        out.with_suffix(".rustc").write_bytes(zlib.compress(b'\n'.join(json.dumps(r).encode()for r in bodies)))
        _,issues,_=at.program((out,name))
    assert any(y["issue"]=="M5" and y["mark"]==mark for y in issues),(mark,label,issues)
    print("caught",name,mark,label,next(y["reason"]for y in issues if y["mark"]==mark))
    stats[label.split()[0]]+=1

def words(name,mark,long,brief=None):
    for key,attr,change in [("explain","data-tooltip-text",long),("brief","data-tooltip-brief",brief or long)]:
        def edit(x,n,r):
            old,new=change
            assert old in x[key] and x[key]==n.get(attr),(x[key],change)
            x[key]=x[key].replace(old,new)
            n.set(attr,x[key])
            x["range" if key=="explain" else "brief_range"]=[0,len(x[key].encode())]
            n.set("data-rv-proofs",f"{x['id']}:0-{x['range'][1]}:0-{x['brief_range'][1]}")
            return f"{key} {old!r} -> {new!r}"
        verify(name,mark,edit)

for name,f in paths.items():
    _,issues,checks=at.program((f,name))
    assert not issues and checks["several array moves"]>0,(name,issues)
    if name!=direct:
        assert checks["array match exits"]==checks["several array moves"]
    print("clean",name,checks["several array moves"],checks["array match exits"])
    stats["clean"]+=1

both="arr@L4-5:branch_line:full_privilege"
one="arr@L5-6:branch_line:full_privilege"
either=both+"_uninit"
join="arr@L6-7:line:full_privilege"
maybe="arr@L7-8:line:full_privilege_uninit"
for name,mark in [(direct,"arr@L3-5:line:full_privilege"),(guard,both)]:
    words(name,mark,("arr[0] and arr[1] were","arr[1] was"),("arr[0] and arr[1]","arr[1]"))
    words(name,mark,("arr[0]","arr[1]"))
    words(name,mark,("arr[1]","arr[2]"))
    words(name,mark,(" and "," or "))
words(guard,one,("arr[1]","arr[0]"))
words(guard,join,("arr[0] may have been moved out. ",""),("Possible move of arr[0]. ",""))
words(guard,join,("arr[0] may have been","arr[0] was"),("Possible move of arr[0].","arr[0] moved out."))
words(guard,join,("arr[1] was moved out. ",""),("arr[1] moved out. ",""))
words(split,either,(" or "," and "))
words(split,either,(" was moved out."," may have been moved out."),(" moved out."," may have been moved out."))
words(split,one,("arr[0]","arr[1]"))
words(split,one,("The String in ",""))
words(split,maybe,("or","and"))
words(split,maybe,("may have been","was"),("Possible move of","Move of"))
for key,value in [("data-rv-leg","4.0"),("data-rv-var","b"),("data-rv-line","4"),("data-rv-line-end","7"),
                  ("data-rv-mark","k=stroke;b=3;h=1;g=4.0;r=5;e=6;p=partly.100n0"),("data-rv-kind","line")]:
    def change(x,n,r):
        assert n.get(key)!=value
        n.set(key,value)
        return "mark "+key
    verify(guard,one,change)
for key in ("move_out","assignment","source","drop","edge","offset","from_end","type"):
    def corrupt(x,n,r):
        move,=[op for op in r["events"] if op["k"]=="Move" and op["at"]==[1,1]]
        if key=="move_out":move["move_out"]=[]
        if key=="assignment":r["events"]=[op for op in r["events"] if op["k"]!="Assignment" or op["at"]!=[1,1]]
        if key=="source":r["sites"]["bb1[1]"]["span"]=r["sites"]["bb5[8]"]["span"]
        if key=="drop":r["events"]=[op for op in r["events"] if op["k"]!="DropSite" or op["at"]!=[10,0]]
        if key=="edge":r["blocks"][9]["targets"]=[[8,0]]
        if key=="offset":move["place"]["projection"][0]["constant_index"]["offset"]=0
        if key=="from_end":move["place"]["projection"][0]["constant_index"]["from_end"]=True
        if key=="type":move["type"]="i32"
        return "compiler "+key
    verify(guard,one,corrupt)
print(dict(stats),sum(stats.values())-stats["clean"],"mutations rejected")
