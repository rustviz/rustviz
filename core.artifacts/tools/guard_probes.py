"""Compile a single use inside the guard, then inside the arm after success."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os,json,sys
sys.path.insert(0,str(Path(__file__).parent))
from operand_probes import check


def inputs():
    for ty,pat,test,cases in [
        ("String","mut x","x.is_empty()",[
            ("drop(x);","E0507"),
            ("let _r=&mut x;","E0596"),
            ("x.clear();","E0596"),
            ("let _s=&x;",None),
        ]),
        ("i32","mut x","x>0",[
            ("let _c=x;",None),
            ("let _r=&mut x;","E0596"),
            ("x=0;","E0594"),
            ("let _s=&x;",None),
        ]),
        ("&mut String","x","x.is_empty()",[
            ("drop(x);","E0507"),
            ("x.clear();","E0596"),
            ("let _s=&x;",None),
        ]),
        ("String","ref mut x","x.is_empty()",[
            ("drop(x);","E0507"),
            ("x.clear();","E0596"),
            ("let _s=&x;",None),
        ]),
        ("String","ref x","x.is_empty()",[
            ("let _s=x;",None),
            ("let _s=&x;",None),
        ]),
    ]:
        for tall in (False,True):
            sep="\n" if tall else " "
            for alt in (False,True):
                if alt:
                    kind=f"Result<{ty},{ty}>"
                    arm=f"Ok({pat}) | Err({pat})"
                else:
                    kind=f"Option<{ty}>"
                    arm=f"Some({pat})"
                for statement,error in [("",None),*cases]:
                    for phase in ("guard","arm"):
                        if not statement and phase=="arm":
                            continue
                        guard=statement if phase=="guard" else ""
                        action=statement if phase=="arm" else ""
                        src=sep.join([f"fn f(mut v:{kind}) {{", "match v {", arm+" if {",guard,test,
                                      "} => {",action,"}", "_ => {}", "}", "}"])
                        yield kind+' '+pat,tall,phase,src,statement,error if phase=="guard" else None


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        jobs=list(pool.map(check,inputs()))
    wrong=[e for e in jobs if not e["ok"]]
    (Path(sys.argv[1])/"guard-probes.json").write_text(json.dumps(jobs,indent=1)+"\n")
    print(len(jobs),"compiles",sum(bool(e["observed"]) for e in jobs),"refusals",len(wrong),"unexpected",wrong[:1])
    assert not wrong
