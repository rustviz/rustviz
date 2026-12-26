"""Move points on the right of an assignment and restoration after the stores."""
import sys,os,json
from itertools import permutations
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def controls():
    src=(Path(__file__).parent.parent/"round5/order/controls/assign.rs").read_text()
    for at,token,expected in [("before refill","s = String", "E0382"),
                              ("after refill","0 }]",None),
                              ("after store","drop(s);",None)]:
        extra="let _test = &s;"
        text=src.replace(token,extra+" "+token,1)
        yield "index",at,text,extra,expected
    for ty in ["String","i32"]:
        for names in ["xy","xyz"]:
            left="("+", ".join(names)+")"
            header="fn f("+", ".join("mut "+n+": "+ty for n in names)+"){"
            for inputs in permutations(names):
                label=ty+" "+left+" from "+"".join(inputs)
                for point in range(len(names)+1):
                    for name in names:
                        extra=f"let _test = &{name};"
                        items=list(inputs)
                        if point<len(items):
                            items[point]="{ "+extra+" "+items[point]+" }"
                        after=point==len(items)
                        line=left+" = ("+", ".join(items)+"); "
                        text=header+" "+line+(extra if after else "")+" }"
                        code="E0382" if ty=="String" and not after and name in inputs[:point] else None
                        yield label,[point,name],text,extra,code
            for seq,missing in [("x=y; y=x;","x"),("y=x; x=y;","y"),("let t=y; y=x; x=t;",None),
                                ("let t=(y,x); x=t.0; y=t.1;",None)]:
                for name in names:
                    extra="let _test=&"+name+";"
                    code="E0382" if name==missing and ty=="String" else None
                    yield ty+" "+seq, name, header+" "+seq+" "+extra+" }",extra,code
    for path in ("t.0","t.1"):
        for point in ("before","between","after"):
            extra="let _test=&"+path+";"
            text="fn f(mut t:(String,String)){ "+(extra if point=="before" else "")
            text+=" t=(t.1,{ "+(extra if point=="between" else "")+" t.0 }); "
            text+=(extra if point=="after" else "")+" }"
            code="E0382" if path=="t.1" and point=="between" else None
            yield "tuple", [path,point], text,extra,code
    for source,declared in [("p.a","a"),("p.b","b")]:
        for point in ("before","between","after"):
            extra="let _test=&"+source+";"
            text="struct P { a:String,b:String } fn f(mut p:P){ "+(extra if point=="before" else "")
            text+=" p=P{ b:p.a, a:{ "+(extra if point=="between" else "")+" p.b } }; "
            text+=(extra if point=="after" else "")+" }"
            code="E0382" if declared=="a" and point=="between" else None
            yield "fields",[source,point],text,extra,code


def inputs():
    for label,point,text,extra,code in controls():
        yield label,False,point,text,extra,code
        a,b=text.split(extra)
        yield label,True,point,a.replace("; ",";\n")+"\n"+extra+"\n"+b.replace("; ",";\n"),extra,code


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers=list(pool.map(check,inputs()))
    failures=[r for r in answers if not r["ok"]]
    out=Path(sys.argv[1])
    (out/"prior-probes.json").write_text(json.dumps(answers,indent=1,ensure_ascii=False)+"\n")
    print(len(answers),"compiles",sum(bool(r["observed"]) for r in answers),"refusals",len(failures),"unexpected",failures[:1])
    assert not failures
