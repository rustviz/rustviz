"""Check the actual expression behind each disputed receiver by an insertion."""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
import json,re,gzip,os,sys
sys.path.insert(0,str(Path(__file__).parent))
from operand_probes import check


def inputs(root,cases):
    src=json.load(open(root/"sources.json"))
    for a in json.load(open(cases)):
        k=a["program"]
        doc=json.load(gzip.open(root/"pages"/(k+".json.gz")))
        marks=doc["checks"]["marks"]
        id=a.get("selected",[a["mark"]])[0]
        col=marks["list"][dict(marks["elements"])[id]]["on"]["Column"]
        file=Path(src[k]).read_text()
        lines=file.splitlines(keepends=True)
        for row in a["at"]:
            i=row-1
            text=lines[i]
            found=re.search(r"\b"+re.escape(col["label"])+r"\[[^\]]+\]",text)
            assert found,(k,text,col["label"])
            pos=sum(map(len,lines[:i]))
            if text.lstrip().startswith(("fn ","pub fn ")):
                pos+=text.index("{")+1
            assert file[:pos+found.end()].isascii()
            for op,code in [("&",None),("","E0507")]:
                use="let taken = "+op+found.group()+";"
                yield k,False,str(row),file[:pos]+use+" "+file[pos:],use,code
    for name,kind in [("VecDeque","std::collections::VecDeque"),("HashMap","std::collections::HashMap")]:
        for element,copy in [("u32",True),("String",False),("T",True),("U",False),("&'static String",True)]:
            arg=kind+"<"+("u32," if name=="HashMap" else "")+element+">"
            index="&7" if name=="HashMap" else "0"
            for ref in ("","&","&mut "):
                for op,code in [("&",None),("",None if copy else "E0507")]:
                    use=f"let taken = {op}x[{index}];"
                    yield ref+arg,False,index,f"fn f<T:Copy,U>(x: {ref}{arg}) {{ {use} }}",use,code


if __name__=="__main__":
    root,cases,out=map(Path,sys.argv[1:])
    with ThreadPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        results=list(pool.map(check,inputs(root,cases)))
    wrong=[x for x in results if not x["ok"]]
    (out/"index-probes.json").write_text(json.dumps(results,indent=1)+"\n")
    print(len(results),"compiles",sum(bool(r["observed"]) for r in results),"refusals",len(wrong),"unexpected",str(wrong[:1])[:517])
    assert not wrong
