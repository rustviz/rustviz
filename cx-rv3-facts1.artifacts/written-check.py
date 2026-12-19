"""Read the committed spelling back against unmodified source and MIR.
Run on the same caches as rv3_attachments.py. The latter also checks SVG
proof text ranges. This reader looks at the operator, the receiver or
brackets, and the number of dereferences in the selected result."""
from read import *
import re
b=Path(os.environ["RUNDIR"])/"big"
counts=collections.Counter()
errors=[]
def check(f,mode):
    d=get(f)
    relevant=[x for x in d["audit"]["records"] if x.get("written") or x.get("operator_place")]
    if not relevant:return
    filename=f.relative_to(b/mode).with_suffix("")
    if filename.parts[0]=="generated":
        source=b/"generated"/filename.name
        if not source.is_file():source=b/"examples"/filename.name
    elif filename.parts[0]=="combos":
        source=b.parent/"dirs/task/ref/combos/programs"/filename.name
    else:source=Path('rustviz-plugin/tests')/filename
    raw=source.read_bytes()
    bodies={r["body"]:r for r in map(json.loads,zlib.decompress(f.with_suffix('.rustc').read_bytes()).splitlines())}
    for x in relevant:
        body=bodies[x["body"]]
        events=[(e,"bb%d[%d]"%tuple(e["at"])) for e in body["events"]]
        route=x["route"]
        if x["fact"]["kind"]=="End":
            route=x["fact"]["operand"]["Reborrow"]["route"]
        calls=[(e,at) for e,at in events if e["k"]=="CallResult" and at in route]
        code=x.get("written")
        part=x.get("operator_place")
        def report(reason):
            errors.append(dict(file=str(filename),proof=x["id"],mark=x["mark"],reason=reason,code=code,part=part,text=x["explain"]))
        def snippet(at):
            a,z=body["sites"][at]["span"]
            return raw[a:z].decode(),z
        def has_call(e,kind):
            return (e["callee"] or "").split("::")[-1] in (kind,kind+"_mut")
        if part:
            counts["projected place"]+=1
            match=False
            for e,at in calls:
                if not (has_call(e,"index") or has_call(e,"deref")):continue
                source_op,end=snippet(at)
                for read,site in events:
                    if site not in x["route"] or read["k"] not in {"Copy","Move","Borrow"}:continue
                    place=read["place"]
                    # A slice pattern may reborrow the entire slice
                    # before extracting an element. Require a unique
                    # definition of that local, the exact dereference,
                    # and the reborrow between the call and the access.
                    origin=e["place"]["local"]
                    if place["local"]!=origin:
                        staged=place["local"]
                        defs=[(v,t) for v,t in events if v["k"] in ("Assignment","CallResult") and v["place"]=={"local":staged,"projection":[]}]
                        if len(defs)!=1:continue
                        _,mid=defs[0]
                        if mid not in route or not route.index(at)<route.index(mid)<route.index(site):continue
                        if not any(v["k"]=="Borrow" and t==mid and v["place"]=={"local":origin,"projection":["deref"]} and
                                   v["store"]=={"local":staged,"projection":[]} for v,t in events):continue
                    expected=(x["fact"]["via"]["Portion"]["source"] if x["fact"]["kind"]=="Result" else
                              x["fact"]["delivery"]["origin"]["Projection"]["part"])
                    if expected["id"]!={"local":origin,"projection":place["projection"]}:continue
                    n=len(place["projection"])
                    if not n or place["projection"][0]!="deref":continue
                    if place["projection"]==["deref"]*n:
                        root=part[n-1:]
                        if not part.startswith("*"*(n-1)):continue
                    elif n==2 and isinstance(place["projection"][1],dict):
                        sub=place["projection"][1]
                        if "constant_index" in sub and not sub["constant_index"]["from_end"]:
                            suffix="["+str(sub["constant_index"]["offset"])+"]"
                        elif "subslice" in sub and sub["subslice"]["from_end"] and not sub["subslice"]["to"]:
                            suffix="["+str(sub["subslice"]["from"])+"..]"
                        elif "field" in sub:
                            suffix="."+part.split(".")[-1]
                            if not snippet(site)[0].endswith(suffix):continue
                        else:continue
                        if not part.endswith(suffix):continue
                        root=part[:-len(suffix)]
                        if root.startswith("(*") and root.endswith(")"):root=root[1:-1]
                    else:continue
                    if not root.endswith(source_op) or not raw[:end].endswith(root.encode()):continue
                    match=True
            if not match:report("projection")
        if not code:continue
        if code=="ImplicitDeref":
            counts["dereferencing"]+=1
            if not any(has_call(e,"deref") and not re.search(r"(?:\.|::)deref(?:_mut)?\s*\(",snippet(at)[0]) for e,at in calls):
                report("dereference")
            continue
        if code=="Coercion":
            counts["coercions"]+=1
            if not any(has_call(e,"deref") and snippet(at)[0].startswith("&") for e,at in calls):
                report("coercion")
            continue
        kind,value=next(iter(code.items()))
        counts[kind]+=1
        if kind=="Method":
            found=False
            for e,at in calls:
                if not has_call(e,"deref"):continue
                source_op,_=snippet(at)
                prefix=re.escape(value["receiver"])+r"\s*\."+re.escape(value["method"])+r"\("
                if re.match(prefix,source_op) and any(
                    (other.get("callee") or "").split("::")[-1]==value["method"] and
                    body["sites"][site]["span"]==body["sites"][at]["span"]
                    for other,site in events if other["k"]=="CallResult"
                ):found=True
            if not found:report("method")
        elif kind in ("Index","Dereference"):
            target="index" if kind=="Index" else "deref"
            if not any(has_call(e,target) and raw[:snippet(at)[1]].endswith(value.encode())
                       and value.endswith(snippet(at)[0]) for e,at in calls):report("operator")
        else:raise ValueError(code)

for mode in sys.argv[1:]:
    for f in files(mode):
        counts["programs"]+=1
        check(f,mode)
for error in errors:print(json.dumps(error,ensure_ascii=False))
print(counts,file=sys.stderr)
if errors:sys.exit(1)
