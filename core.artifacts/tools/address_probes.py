"""What may the student reassign after a shared coercion?

Each prediction is made from the declared input and result, before the
compiler has run. Test the slot, never a value obtained by running code.
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json,sys,os
sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def levels():
    for layers in range(1,4):
        for extra in range(1,4):
            for kind in ("slot","field","element"):
                yield layers,extra,1,kind
    for extra in range(1,4):
        for output in range(1,extra+2):
            yield 1,extra,output,"keep"


def cases():
    for layers,extra,output,kind in levels():
        source="&'a "*layers+"String"
        ty,mbr={"slot":(source,""),"field":("("+source+",i32)",".0"),
                "element":("["+source+";1]","[0]"),"keep":(source,"")}[kind]
        left="fn f<'a>(mut x:"+ty+", v:"+source+") { "
        place="x"+mbr
        line="let h:"+"&"*output+"String = "+"&"*extra+place+"; "
        name=" ".join(map(str,[kind,layers,extra,output]))
        for code,expected in [(place+"=v;","E0506"),("let _r=&mut "+place+";","E0502")]:
            yield name,"before",left+code+line+"drop(h);}",code,None
            yield name,"during",left+line+code+"drop(h);}",code,expected if output>layers else None
            yield name,"after",left+line+"drop(h);"+code+"}",code,None
        for code,error in [("h.clear();","E0596"),("let _n=h.len();",None)]:
            yield name,"receiver",left+line+code+"drop(h);}",code,error
    for n in range(1,4):
        for place,ty in [("x","&'a String"),("x.0","(&'a String,i32)"),("x[0]","[&'a String;1]")]:
            for count in [1,2]:
                code=place+"=v;"
                body="fn take<'a>(mut x:"+ty+",v:&'a String)->&'a String { let y:"+"&"*count+"String="+"&"*n+place+"; "
                yield place,"local",body+code+" drop(y); v }",code,None if count==1 else "E0506"
        code="s.clear();"
        before="fn take(mut s:String){ let x=&s; let h:&String="+"&"*n+"x; "
        yield "source","during",before+code+" drop(h); }",code,"E0502"
        yield "source","after",before+"drop(h);"+code+" }",code,None


def trials():
    for label,point,text,extra,code in cases():
        yield label,False,point,text,extra,code
        a,b=text.split(extra)
        yield label,True,point,a.replace("; ",";\n")+"\n"+extra+"\n"+b,extra,code


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers=list(pool.map(check,trials()))
    bad=[r for r in answers if not r["ok"]]
    (Path(sys.argv[1])/"address-probes.json").write_text(json.dumps(answers,indent=1,ensure_ascii=False)+"\n")
    print(len(answers),"trials",sum(bool(r["observed"]) for r in answers),"refusals",len(bad),"unexpected",bad[:1])
    assert not bad
