"""Ask rustc which type each of the selected accesses can take by value."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import json,os,sys
sys.path.insert(0,str(Path(__file__).parent))
from operand_probes import check

def inputs():
    base="""use std::ops::{Deref,DerefMut};
struct W<T>(T);
impl<T> Deref for W<T> {
    type Target=T;
    fn deref(&self)->&T { &self.0 }
}
"""
    unique="""impl<T> DerefMut for W<T> {
    fn deref_mut(&mut self)->&mut T { &mut self.0 }
}
"""
    for mutable in [False,True]:
        prefix=base+(unique if mutable else "")
        def trial(ty,expr,code=None):
            statement=f"let taken = {expr};"
            src=prefix+f"fn f<U,T:Copy>(mut s:{ty}) {{ {statement} }}"
            return ("DerefMut " if mutable else "Deref ")+ty,False,expr,src,statement,code
        for t,copy in [("U",False),("T",True),("i32",True),("String",False),
                       ("Vec<String>",False),("&'static String",True),
                       ("&'static mut String",False),("(String,i32)",False)]:
            owner="W<"+t+">"
            yield trial(owner,"s")
            yield trial(owner,"s.0")
            yield trial(owner,"&*s")
            yield trial(owner,"&mut *s",None if mutable else "E0596")
            yield trial(owner,"*s",None if copy else "E0507")
            for r in ["&","&mut ","Box"]:
                arg=r+owner if r!="Box" else "Box<"+owner+">"
                yield trial(arg,"*s",None if r=="Box" else "E0507")
                yield trial(arg,"**s",None if copy else "E0507")
                yield trial(arg,"&**s")
            yield trial("Box<"+t+">","*s")
            yield trial("W<"+owner+">","**s",None if copy else "E0507")
        prefix+="struct Data { name:String,n:i32 }"
        for op,code in [("s.name","E0507"),("s.n",None),("s.0.name",None),
                        ("s.0.n",None),("&s.name",None),
                        ("&mut s.name",None if mutable else "E0596")]:
            yield trial("W<Data>",op,code)
        for n in ("name","n"):
            yield trial("Box<Data>","s."+n)
    prefix=""
    for kind in ("std::rc::Rc","std::sync::Arc","std::mem::ManuallyDrop"):
        for t,copy in [("String",False),("i32",True)]:
            arg=kind+"<"+t+">"
            yield trial(arg,"*s",None if copy else "E0507")
            yield trial(arg,"&*s")

if __name__=="__main__":
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results=list(pool.map(check,inputs()))
    wrong=[r for r in results if not r["ok"]]
    (Path(sys.argv[1])/"deref-probes.json").write_text(json.dumps(results,indent=1)+"\n")
    print(len(results),"compiles",sum(bool(r["observed"]) for r in results),"refusals",len(wrong),"unexpected",wrong[:1])
    assert not wrong
