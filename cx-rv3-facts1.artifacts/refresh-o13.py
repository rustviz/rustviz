"""Replay the two CP57 to CP58 wording changes from o13, on a copy of its evidence."""
import gzip,json,os,shutil,subprocess,sys,zlib
from pathlib import Path
B=Path(os.environ["RUNDIR"])/"big"
A=Path(__file__).resolve().parent
sources=list(map(Path,sys.argv[3:]))
old=next(f for f in sources if f.name=="links2-13")
new=B/"o13-condition-quotes"
new.mkdir(exist_ok=True)
shutil.copyfile(old/"keys.tsv.gz",new/"keys.tsv.gz")
name="issue_1909_sibling_move.rs"
raw=(B/sys.argv[1]/(name+".rustc")).read_bytes()
bodies={b["body"]:b for b in map(json.loads,zlib.decompress(raw).splitlines())}
changed=set()
with gzip.open(old/"evidence.jsonl.gz") as inp, gzip.open(new/"evidence.jsonl.gz","wt") as out:
    for item in map(json.loads,inp):
        event=item["event"]
        key=event["body"],event["index"]
        if item["program"]==name and key in {(3,35),(4,41)}:
            b=bodies[event["body"]]
            block=b["blocks"][12]
            disc=b["events"][25]
            end=b["events"][key[1]]
            assert end["k"]=="ScopeEnd" and end["at"]==event["at"] and end["place"]["local"]==9
            assert disc["op"]=="Discriminant" and disc["at"]==[12,2] and disc["place"]==block["tested"]
            assert block["end"]==[12,3] and block["switch"]==[["1",13]]
            assert disc["variants"][1]["name"]=="Some" and disc["variants"][1]["tag"]=="1"
            assert [14,0] in b["blocks"][13]["targets"]
            init=b["events"][27]
            assert init["k"]=="Assignment" and init["place"]==end["place"] and init["at"]==[14,1]
            claim,=item["claims"]
            cite,=claim["cites"]
            assert claim["via"]==[27] and cite["binding"]==[key[0],9]
            assert cite["quotes"]==[["In the Some arm, s goes out of scope."]]*2
            cite["quotes"]=[["When Rust matches Some, s goes out of scope."]]*2
            print(name,key,disc["at"],block["switch"],init["at"],end["at"],cite["id"],cite["quotes"])
            changed.add(key)
        print(json.dumps(item,ensure_ascii=False),file=out)
assert changed=={(3,35),(4,41)}
subprocess.run([sys.executable,A/"integrated-evidence.py",sys.argv[2],*(new if p==old else p for p in sources)],check=True)
