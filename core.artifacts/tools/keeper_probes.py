"""Ask rustc which of two values prevents a move or an exclusive borrow."""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import itertools, json, os, sys

sys.path.insert(0,str(Path(__file__).resolve().parent))
from operand_probes import check


def trials():
    for named,outer,inner,tall in itertools.product((False,True),repeat=4):
        decl="H(&s)" if named else "&H(&s)"
        source=[
            "struct H<'a>(&'a String);",
            "impl Drop for H<'_> { fn drop(&mut self) {} }",
            "fn f(mut s:String) {",
            "let a="+decl+";" if outer else "",
            "{",
            "let b="+decl+";" if inner else "",
            "#inside",
            "}",
            "#after",
            "}",
        ]
        original=("\n" if tall else " ").join(source)
        case=f"{decl} outer={outer} inner={inner}"
        def trial(where,insert,code):
            src=original.replace("#"+where,insert).replace("#inside","").replace("#after","")
            return case,tall,where,src,insert,code
        yield trial("unchanged","",None)
        for where in ("inside","after"):
            present=outer or (inner and where=="inside")
            for use,code in (("drop(s);","E0505"),("s.clear();","E0502"),("let _=s.len();",None)):
                yield trial(where,use,code if present else None)


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as p:
        results=list(p.map(check,trials()))
    out=Path(sys.argv[1])
    (out/"keeper-probes.json").write_text(json.dumps(results,indent=1)+"\n")
    failures=[r for r in results if not r["ok"]]
    print(len(results),"compiles",sum(bool(r["observed"]) for r in results),"refusals",
          len(failures),"unexpected",failures[:1])
    assert not failures
