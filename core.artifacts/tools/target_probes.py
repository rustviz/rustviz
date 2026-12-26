"""Let rustc decide what can be taken through a reference or an index."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os,json,sys
sys.path.insert(0,str(Path(__file__).parent))
from operand_probes import check


def inputs():
    for fixture,anchor,name in [
        ("inline/brief_conditions_a_deep_pointer_does_not_certify_read_only","let r = &x;","r"),
        ("inline/brief_conditions_atomic_store_is_legal_through_a_shared_pointer","let r = &x;","r"),
        ("interior_mut_opaque","let r = &fns;","r"),
        ("book/c10_03_trait_impl","fn summarize(&self) -> String {","self"),
    ]:
        src=(Path("rustviz-plugin/tests")/(fixture+".rs")).read_text()
        assert src.count(anchor)==1
        for op,code in [("&*",None),("*","E0507")]:
            statement=f"let taken = {op}{name};"
            yield fixture,False,op,src.replace(anchor,anchor+" "+statement),statement,code
    movable=[
        ("i32",True),("String",False),("Vec<i32>",False),("&'static String",True),
        ("&'static mut i32",False),("[String; 2]",False),("[u32; 2]",True),
        ("U",False),("T",True),
    ]
    unsized=[("str",False),("[i32]",False),("[String]",False)]
    for field in (False,True):
        prefix="struct Holder<T>(T);" if field else ""
        name="v.0" if field else "v"
        def trial(kind,op,code):
            arg="Holder<"+kind+">" if field else kind
            statement=f"let owned = {op};"
            src=f"{prefix} fn f<T:Copy,U>(v:{arg}) {{ {statement} }}"
            return arg,False,op,src,statement,code
        for ref in ("&","&mut "):
            for ty,copy in movable+unsized:
                kind=ref+ty
                yield trial(kind,"&*"+name,None)
                yield trial(kind,"*"+name,None if copy else "E0277" if (ty,copy) in unsized else "E0508" if ty.startswith("[") else "E0507")
        for base,code in (("Vec<{}>","E0507"),("[{};2]","E0508"),("[{}]","E0508")):
            for ty,copy in movable:
                for ref in ("","&","&mut "):
                    if not ref and base=="[{}]":
                        continue
                    kind=ref+base.format(ty)
                    yield trial(kind,"&"+name+"[0]",None)
                    yield trial(kind,name+"[0]",None if copy else "E0508" if ty.startswith("[") else code)
    for ty in ("[String;2]","[i32;2]"):
        src=f"fn f(v:{ty}) {{ let [first,_]=v; }}"
        yield ty,False,"pattern",src,"",None


if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        jobs=list(pool.map(check,inputs()))
    wrong=[e for e in jobs if not e["ok"]]
    (Path(sys.argv[1])/"target-probes.json").write_text(json.dumps(jobs,indent=1)+"\n")
    print(len(jobs),"compiles",sum(bool(e["observed"]) for e in jobs),"refusals",len(wrong),"unexpected",wrong[:1])
    assert not wrong
