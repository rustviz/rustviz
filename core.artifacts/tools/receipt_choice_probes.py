"""Compile uses after each alternative and after the common assignment."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os,sys,json
sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def programs():
    for label,left,right,write,code in [
        ("move","a","b","let _check = &{};","E0382"),
        ("move same","a","a","let _check = &{};","E0382"),
        ("shared","&a","&b","{}.clear();","E0502"),
        ("shared same","&a","&a","{}.clear();","E0502"),
        ("mutable","&mut a","&mut b","let _check = &{};","E0502"),
        ("literal",'"text"',"b.as_str()","{}.clear();","E0502"),
        ("moved argument","left(a)","right(b)","let _check = &{};","E0382"),
        ("call or move","a","right(b)","let _check = &{};","E0382"),
    ]:
        for shape in ["if","loop","match","field"]:
            start="fn left(x:String)->String{x} fn right(x:String)->String{x} struct Row<T>{name:T} fn f(c:bool,mut a:String,mut b:String) { "
            if shape=="loop":
                stmt="let r = loop { if c { break {A} } else { break {B} } }; "
            elif shape=="match":
                stmt="let r = match c { true=>{A},false=>{B} }; "
            elif shape=="field":
                stmt="let row = Row { name: if c { {A} } else { {B} } }; let r=row.name; "
            else:
                stmt="let r = if c { {A} } else { {B} }; "
            for which in "ab":
                extra=write.format(which)
                def mentions(s):return which in s.replace(".as_str()","")
                for site in ["left","right","after","before"]:
                    def arm(name,expr):
                        if name!=site:return expr
                        return "{let temp="+expr+"; "+extra+" temp }"
                    text=start+(extra if site=="before" else "")
                    text+=stmt.replace("{A}",arm("left",left)).replace("{B}",arm("right",right))
                    text+=(extra if site=="after" else "")+" drop(r); }"
                    used=(site in ["after","left"] and mentions(left)) or (site in ["after","right"] and mentions(right))
                    yield label,shape,site,text,extra,code if used else None


def trials():
    for label,shape,site,text,extra,code in programs():
        for multiline in [False,True]:
            if multiline:
                a,b=text.split(extra)
                text=a.replace("; ",";\n")+"\n"+extra+"\n"+b.replace("; ",";\n")
            yield label+" "+shape,multiline,site,text,extra,code


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        answers=list(pool.map(check,trials()))
    bad=[r for r in answers if not r["ok"]]
    (Path(sys.argv[1])/"receipt-probes.json").write_text(json.dumps(answers,indent=1,ensure_ascii=False)+"\n")
    print(len(answers),"trials",sum(bool(r["observed"]) for r in answers),"refusals",len(bad),"unexpected",bad[:1])
    assert not bad
