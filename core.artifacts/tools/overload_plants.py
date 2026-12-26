"""Mutate rule counts, selected place and star depth on the controlled examples."""
import gzip,json,sys
from collections import Counter
from pathlib import Path
sys.path.insert(0,str(Path(__file__).parent))
from overload_headers import review


if __name__=="__main__":
    root=Path(sys.argv[1])
    output=Path(sys.argv[2])
    output.mkdir(parents=True,exist_ok=True)
    counts=Counter()
    for k,v in json.load(open(root/"sources.json")).items():
        filename=root/"pages"/(k+".json.gz")
        page=json.load(gzip.open(filename))
        assert not review((v,filename))[1]
        def expect(label,mid,test):
            file=output/filename.name
            with gzip.GzipFile(file,"wb",mtime=0) as f:
                f.write(json.dumps(page,ensure_ascii=False).encode())
            s,p,r=review((v,file))
            assert any(why==test and which==mid for why,which,*_ in p),(label,mid,test,p)
            counts[label]+=1
        for mid,claims in page["claims"].items():
            for j,claim in enumerate(claims):
                if not isinstance(claim["claim"],dict):continue
                args=claim["claim"].get("Declared")
                if not args or not isinstance(args["rule"],dict):continue
                if "ThroughDeref" not in args["rule"]:continue
                d=args["rule"]["ThroughDeref"]
                d["depth"]+=4
                expect("wrong number of stars",mid,"text or place")
                d["depth"]-=4
                local=args["what"]["place"]
                saved=local["local"]
                local["local"]=100000
                expect("wrong receiver",mid,"text or place")
                local["local"]=saved
                claims[j]={"claim":{}}
                expect("omission",mid,"wrong depth or count")
                claims[j]=claim
                claims.append(claim)
                expect("twice",mid,"wrong depth or count")
                claims.pop()
    assert len(counts)==4 and len(set(counts.values()))==1
    (output/"mutations.json").write_text(json.dumps(counts,indent=1,sort_keys=True)+"\n")
    print("mutations",sum(counts.values()),counts)
