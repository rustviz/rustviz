"""At which return has this name entered scope?

Compile a use just before each return. An initialized name can be read.
An uninitialized name is known but rejected for a different reason.
A shadowing initializer can still see the outer name.
"""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json,os,sys

sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def cases():
    for name,source,entered,skipped in [
        ("choice", "fn f(a:bool,b:bool)->i32 { let n=if a { @ return 10 } else { 1 }; if b { # return 20; } n }","n","E0425"),
        ("declared","fn f(a:bool,b:bool)->i32 { let n:i32; if a { @ return 10; } n=1; if b { # return 20; } n }","n","E0381"),
        ("owned","fn f(a:bool,b:bool)->String { let n=if a { @ return String::new() } else { String::from(\"yes\") }; if b { # return String::new(); } n }","n","E0425"),
        ("else","fn f(a:Option<String>,b:bool)->Option<String> { let Some(n)=a else { @ return None; }; if b { # return None; } Some(n) }","n","E0425"),
        ("question","fn f(a:Option<u32>,b:bool)->Option<u32> { let n=({ @ a })?; if b { # return None; } Some(n) }","n","E0425"),
        ("match","fn f(a:Option<u32>,b:bool)->Option<u32> { let n=match a {Some(v)=>v,None=>{ @ return None }}; if b { # return None; } Some(n) }","n","E0425"),
        ("tuple","fn f(a:Option<u32>,b:bool)->Option<u32> { let pair=(1,({ @ a })?); if b { # return None; } Some(pair.0) }","pair","E0425"),
        ("binding","fn f(a:Option<u32>,b:bool)->Option<u32> { let (n,t)=(1,({ @ a })?); if b { # return None; } Some(n+t) }","n","E0425"),
        ("loop","fn f(mut a:bool,b:bool)->i32 { loop { let n=if a { @ break 10 } else { 1 }; if b { # break n; } a=true; } }","n","E0425"),
        ("shadow","fn f(n:String,a:Option<u32>,b:bool)->Option<u32> { let n=({ @ a })?; if b { # return None; } Some(n) }","n",None),
    ]:
        for part,point,want in (("control","",None),("before","@",skipped),("after","#",None)):
            ty="String" if point=="@" else "u32"
            use=(f"let _check:&{ty}=&n;" if name=="shadow" else f"let _check=&{entered};") if point else ""
            text=source.replace("@",use if point=="@" else "").replace("#",use if point=="#" else "")
            yield name, False, part, text, use, want


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        records=list(pool.map(check,cases()))
    bad=[r for r in records if not r["ok"]]
    print("scope trials",len(records),Counter(r["expected"] for r in records),bad[:1])
    Path(sys.argv[1]).write_text(json.dumps(records,indent=1)+"\n")
    assert not bad
