"""Inserted uses at the order boundaries. Compile each on one line and several."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json,os,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def examples():
    yield "guard reads before taking", (
        "fn f(o: Option<String>) { match o { Some(mut s) if { #a s.is_empty() } => { #b drop(s); }, _=>{ #c } } }"
    ),dict(a=("drop(s);","E0507"),b=("s.clear();",None),c=("drop(o);",None))
    yield "whole still available in guard", (
        "fn f(o: Option<String>) { match o { Some(s) if { #a s.is_empty() } => { #b drop(s); }, _=>{} } }"
    ),dict(a=("let _ = &o;",None),b=("let _ = &o;","E0382"))
    yield "take after testing", (
        "fn f(o: Option<String>) { let Some(s)=o else { #a return }; #b drop(s); }"
    ),dict(a=("drop(o);",None),b=("drop(o);","E0382"))
    yield "format arguments left to right", (
        'fn length(x:&str)->usize{x.len()} fn f(mut t:String) { #a println!("{} {}",t,{ #b length(&t) }); #c }'
    ),dict(a=("t.clear();",None),b=("t.clear();","E0502"),c=("t.clear();",None))
    yield "replacement uses old value", (
        "fn f(mut s:String) { s = { #a s.clone() }; #b }"
    ),dict(a=("let _ = &s;",None),b=("drop(s);",None))
    yield "index obtains the mutable place", (
        "fn f(mut v:Vec<String>,s:String) { #a v[{ #b 0 }] = s; #c }"
    ),dict(a=("v.clear();",None),b=("v.clear();","E0499"),c=("v.clear();",None))
    yield "assignment evaluates right first", (
        "fn f(mut v:Vec<String>,mut s:String) { #a v[{ #b s = String::new(); #c 0 }] = s; #d }"
    ),dict(a=("let _ = &s;",None),b=("let _ = &s;","E0382"),c=("let _ = &s;",None),d=("drop(s);",None))
    yield "successive moves", (
        "fn f(mut s:String) { #a drop(s); #b s=String::new(); #c drop(s); #d }"
    ),dict(a=("let _=&s;",None),b=("let _=&s;","E0382"),c=("let _=&s;",None),d=("let _=&s;","E0382"))
    yield "two arguments use successive values", (
        "fn both(_:String,_:String) {} fn f(mut s:String) { both(s,{ #a s=String::new(); #b s }); #c }"
    ),dict(a=("let _=&s;","E0382"),b=("let _=&s;",None),c=("let _=&s;","E0382"))
    yield "alternative moves", (
        "fn f(s:String,b:bool) { if b { #a drop(s); #b } else { #c drop(s); #d } }"
    ),dict(a=("let _=&s;",None),b=("let _=&s;","E0382"),c=("let _=&s;",None),d=("let _=&s;","E0382"))


def inputs():
    for case,src,edits in examples():
        for tall in [False,True]:
            shape=src if not tall else src.replace("{ ","{\n").replace("; ",";\n").replace(" }","\n}")
            for key,(insert,code) in [("control",("",None)),*edits.items()]:
                text=shape
                for hole in edits:
                    text=text.replace("#"+hole,insert if key==hole else "")
                yield case,tall,key,text,insert,code


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results=list(pool.map(check,inputs()))
    Path(sys.argv[1]).write_text(json.dumps(results,indent=1)+"\n")
    failures=[r for r in results if not r["ok"]]
    print(len(results),"compiles",sum(bool(r["observed"]) for r in results),
          "refusals",len(failures),"unexpected",failures[:1])
    assert not failures
