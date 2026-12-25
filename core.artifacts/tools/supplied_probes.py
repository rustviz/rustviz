"""A call can receive one of two references while both loans stay live.

Check the arms and the join. Repeat with and without later reads of the
independent references and contrast a call with two explicit inputs.
"""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import sys,os,json

sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def cases():
    decl="""fn id(s:&String)->&String{s}
fn both<'a>(s:&'a String,t:&'a String)->&'a String{if s.len()>t.len(){s}else{t}}
fn read(_: &String){}
fn input(a:String,b:String,c:bool){
   let r=&a; let other=&b;
"""
    for name,left,right,call in [
        ("single","r","other","id(choice)"),
        ("option","Some(r)","Some(other)","choice.unwrap()"),
    ]:
        for later in [True,False]:
            program=decl+f"let choice=if c {{ @ {left} }} else {{ # {right} }}; let result={call}; $ "
            program+=("read(r); read(other); " if later else "")+"read(result); % }"
            for point,where in (("left","@"),("right","#"),("join","$"),("after","%"),("control","")):
                for arg in "ab" if where else " ":
                    use=f"let _test={arg};" if where else ""
                    text=program
                    for at in "@#$%":
                        text=text.replace(at,use if at==where else "")
                    blocked=where in ("@","#","$") and (later or point=="join" or (arg=="a")== (point=="left"))
                    yield name,later,point,text,use,"E0505" if blocked else None
    for name,init,call,owners in [
        ("both","","both(r,other)","ab"),
        ("array","let mut v=[r,other]; let last=String::new(); v[0]=&last; let chosen=v[c as usize];","chosen.as_str()",["a","b","last"]),
    ]:
        for arg in owners:
            for point in ["before","after"]:
                use=f"let _test={arg};"
                text=decl+init+f"let result={call}; "+(use if point=="before" else "")+"let _read=&result; "+(use if point=="after" else "")+"}"
                yield name,False,point,text,use,"E0505" if point=="before" else None


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        records=list(pool.map(check,cases()))
    bad=[r for r in records if not r["ok"]]
    print("supplied trials",len(records),Counter(r["expected"] for r in records),len(bad),bad[:1])
    Path(sys.argv[1]).write_text(json.dumps(records,indent=1)+"\n")
    assert not bad
