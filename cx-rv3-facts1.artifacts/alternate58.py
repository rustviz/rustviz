"""Keep the edited panel when an independent second claim survives.
Requiring all four credits to vanish would leave the new claim untested."""
from pathlib import Path
from collections import Counter
import sys, json, re, shutil, subprocess, tempfile, zlib
from xml.sax.saxutils import escape
sys.path.insert(0,str(Path(__file__).parent/"links"))
from svg_replays import base, read, rb, words

version=base/sys.argv[1]
trials=[
    ("combos/enum_nested_match_or_pat_move",18,(0,2), (4,8),
     "Wrap value","Next value","unwrap_text receives Wrap(…)."),
    ("combos/fsm_two_phase_vec_push_enum",10,(12,16), (14,21),
     "second field","first field","push receives Index(…)."),
]
jobs=[]
with tempfile.TemporaryDirectory(dir=base) as folder:
    tmp=Path(folder)
    for name,owner,inner,outer,a,z,statement in trials:
        doc=read(version,name,owner)
        n=doc.conclusions[doc.reasons[inner[0]][0]][1][0][0]
        mark=doc.d.marks[n]
        stem=name+".rs.z"
        source=version/stem
        raw=json.loads(zlib.decompress(source.read_bytes()))
        print(name,owner,n,mark.id,mark.words)
        for problem in ("control","inner","both"):
            for s in ((0,) if problem=="control" else (0,1)):
                t=raw["timeline_panel"]
                if problem!="control":
                    key="(?:"+"|".join(map(re.escape,sorted({mark.id,escape(mark.id)})))+")"
                    def change(m):
                        altered=words(s,a,z)(m[0])
                        if problem=="both":
                            altered=words(s,statement,statement.replace("receives","returns"))(altered)
                        return altered
                    t,count=re.subn(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>',change,t)
                    assert count==1 and t!=raw["timeline_panel"]
                batch=tmp/"in"/str(len(jobs))
                item=batch/stem
                item.parent.mkdir(parents=True)
                item.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw["code_panel"],timeline_panel=t)).encode()))
                shutil.copyfile(source.with_suffix(".rustc"),item.with_suffix(".rustc"))
                jobs.append((batch,name,owner,n,inner,outer,problem,s,statement))
    subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",tmp/"in",tmp/"view"],check=True)
    rb.args.view=tmp/"view"
    for f in list(rb.args.view.iterdir()):
        f.rename(f.with_name("hit-"+f.name))
    for batch,name,owner,n,inner,outer,problem,s,statement in jobs:
        b=read(batch,name,owner)
        m=b.d.marks[n]
        assert m.hit
        print(name,problem,s,[(i,b.reasons[i]) for i in inner+outer])
        assert all(bool(b.reasons[i])==(problem=="control") for i in inner)
        assert all(bool(b.reasons[i])==(problem!="both") for i in outer)
        if problem=="inner":
            assert all(t.endswith(statement) for t in m.words)
            for i in outer:
                for j in b.reasons[i]:
                    ids,hits,reason=b.conclusions[j]
                    print(i,ids,hits,reason)
                    assert set(ids)==set(outer)
                    assert hits==[(n,[1,1],[1,1])]
print("replays",len(jobs),dict(Counter(t[6] for t in jobs)))
