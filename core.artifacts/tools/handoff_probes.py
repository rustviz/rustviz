"""Permissions at opposite ends of an implicit mutable-to-shared adjustment."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os,sys,json
sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def controls():
    for label,binding,mutable,exclusive in [
        ("explicit shared","let r: &String = &mut s;",False,True),
        ("ordinary","let r = &s;",False,False),
        ("inferred mutable","let r = &mut s;",True,True),
        ("explicit dereference","let r = &*(&mut s);",False,True),
        ("through call","let r = down(&mut s);",False,True),
        ("assigned shared","let r: &String; r = &mut s;",False,True),
        ("returned","let r = outer(&mut s);",False,True),
    ]:
        start="fn down(a:&mut String)->&String { a } fn outer(a:&mut String)->&String { &mut *a } fn f(mut s:String) { "+binding
        for term in ["drop(r);","let _n=r.len();"]:
            for extra,code in [
                ("let _read = &s;", "E0502" if exclusive else None),
                ("let _write = &mut s;","E0499" if exclusive else "E0502"),
                ("drop(s);","E0505"),
                ("let _p = &*r;",None),
                ("r.clear();",None if mutable else "E0596"),
                ("let _p = &mut *r;",None if mutable else "E0596"),
                ("drop(*r);","E0507"),
            ]:
                yield label,term+" before",start+" "+extra+" "+term+" }",extra,code
            for extra in ["let _read = &s;","s.clear();","drop(s);"]:
                yield label,term+" after",start+" "+term+" "+extra+" }",extra,None
    for postfix in ["", ".0"]:
        ty="(String,String)" if postfix else "String"
        s="s"+postfix
        for expected,expression in [("E0502","&mut "+s),(None,"&"+s)]:
            for call in [False,True]:
                extra="let _taken = &"+s+";"
                text="fn see(_: &String, _: ()) {} fn f(mut s:"+ty+") { "
                if call:
                    text+="see("+expression+", { "+extra+" });"
                else:
                    text+="let r: &String = "+expression+"; "+extra+" drop(r);"
                yield ty,"call" if call else "store",text+" }",extra,expected
    for ty,mutable in [("&'a mut String",True),("&'a String",False)]:
        start="fn f<'a>(mut x:"+ty+", mut y:"+ty+") { "
        for name in ("x","y"):
            for point in ("before","between","after"):
                extra="let _read=&"+name+";"
                text=start+(extra if point=="before" else "")+" (x,y)=(y,{ "
                text+=(extra if point=="between" else "")+" x }); "+(extra if point=="after" else "")+" }"
                code="E0382" if point=="between" and mutable and name=="y" else None
                yield ty,point,text,extra,code
            extra=name+".clear();"
            yield ty,"use new value",start+" (x,y)=(y,x); "+extra+" }",extra,None if mutable else "E0596"
    for extra,code in [("let _read = &s;",None),("s.clear();","E0502"),("*r=&t;",None),
                       ("r.clear();","E0596")]:
        text="fn f(mut s:String,t:String){ let r = &mut &s; "+extra+" drop(r); }"
        yield "outer mutable","before",text,extra,code


def trials():
    for label,point,text,extra,code in controls():
        yield label,False,point,text,extra,code
        l,r=text.split(extra)
        yield label,True,point,l.replace("; ",";\n")+"\n"+extra+"\n"+r,extra,code


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers=list(pool.map(check,trials()))
    bad=[r for r in answers if not r["ok"]]
    (Path(sys.argv[1])/"handoff-probes.json").write_text(json.dumps(answers,indent=1,ensure_ascii=False)+"\n")
    print(len(answers),"trials",sum(bool(r["observed"]) for r in answers),"refusals",len(bad),"unexpected",bad[:1])
    assert not bad
