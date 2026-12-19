"""Mutate raw SVG. Re-run Chromium before asking the independent checkers.

Each order challenge must be detected in exactly the affected styles.
Neither producer records nor proof labels enter the reader's verdict.
"""
import json,re,shutil,subprocess,sys,tempfile,zlib,runpy
from collections import Counter
from pathlib import Path
from observe_case import base,rb,only
from links.svg_replays import words
from rv3_interval_order import inspect as order
from rv3_trait_objects import inspect as types
from rv3_previous_loop import inspect as prior

spec=runpy.run_path(str(Path(__file__).with_name("interval65-controls.py")))
inputs=spec["inputs"]
alter=spec["alter"]
REVERSED="release before ordinary borrow"
DYNAMIC="trait object conversion or lifetime"
LOOP="previous iterator not identified"


def others(m,svg,key,styles):
    for s in styles:
        if key=="generic":
            svg=alter(svg,m,words(s,"loop on L17","loop"))
        elif key=="other":
            svg=alter(svg,m,words(s,"loop on L17","loop on L13"))
        elif key=="after":
            svg=alter(svg,m,words(s,"runs out of items","gets an item"))
        elif key=="value":
            svg=alter(svg,m,words(s,"is already","turns into"))
        elif key=="target":
            svg=alter(svg,m,words(s,"For the return value" if "For the return value"in m.words[s]else
                              "For r2" if "For r2"in m.words[s]else "For f","For another"))
        elif key=="type":
            svg=alter(svg,m,words(s,"trait object","slice"))
        elif key=="source":
            svg=alter(svg,m,words(s,"moved from g" if "moved from g" in m.words[s]else
                             "to *r" if "to *r" in m.words[s]else "of as_ref","from somewhere else"))
        elif key=="lifetime":
            svg=alter(svg,m,words(s,"checks its lifetime","allocates memory"))
        else:raise AssertionError(key)
    return svg


def corrupt_range(s):
    def change(tag):
        # Damage only one of the two offset ranges.
        def run(m):
            start,mid,stop=m.groups()
            return (start+"1-"+mid+stop if s==0 else start+"0-"+mid+"1-")
        out,n=re.subn(r'(data-rv-proofs="\d+:)0-(\d+:)(0-)',run,tag,count=1)
        assert n==1
        return out
    return change


def cases(root):
    for name,bid,i,n in spec["loans"]:
        b=inputs(root,name,bid)
        m=spec["selected"](b,i,n)
        call=only(q for q in b.d.marks if q.handle==m.handle and q.role=='call'and q.line==m.line and q.lane==m.lane)
        assert call
        raw=json.loads(zlib.decompress((root/(name+".rs.z")).read_bytes()))["timeline_panel"]
        yield name,raw,"control",m,order,REVERSED,[]
        for witness in (call,m):
            for s in (0,1):
                yield name,alter(raw,witness,corrupt_range(s)),witness.role+" range",m,order,REVERSED,[s]
        for variant,op in [('removed',lambda t:re.sub(r' data-rv-before="[^"]+"','',t)),
                           ('redirected',lambda t:re.sub(r'data-rv-before="[^"]+"','data-rv-before="99999"',t))]:
            yield name,alter(raw,call,op),variant,m,order,REVERSED,[0,1]
    for name,bid,n,start in spec["types"][:3]:
        b=inputs(root,name,bid)
        m=only(m for m in b.d.marks if m.role=='dot'and m.hit and 'is already' in m.words[0]
               and 'trait object'in m.words[0])
        assert m
        raw=json.loads(zlib.decompress((root/(name+".rs.z")).read_bytes()))["timeline_panel"]
        yield name,raw,"control",m,types,DYNAMIC,[]
        for variant in ("value","source","target","type","lifetime"):
            for s in ((0,)if variant=="lifetime"else(0,1)):
                yield name,others(m,raw,variant,[s]),variant+" "+str(s),m,types,DYNAMIC,[None]
    name="for_iterator_drop"
    b=inputs(root,name,3)
    m=only(m for m in b.d.marks if m.role=='dot'and m.line==21 and m.hit and m.binding and m.binding.local==114)
    raw=json.loads(zlib.decompress((root/(name+".rs.z")).read_bytes()))["timeline_panel"]
    yield name,raw,"control",m,prior,LOOP,[]
    for variant in ("generic","other","after"):
        for styles in ([0],[1]):
            yield name,others(m,raw,variant,styles),variant,m,prior,LOOP,styles


def main(root):
    with tempfile.TemporaryDirectory(prefix="interval-",dir=base)as temp:
        work=Path(temp)
        jobs=[]
        for name,svg,variant,m,check,category,expected in cases(root):
            src=root/(name+".rs.z")
            panel=json.loads(zlib.decompress(src.read_bytes()))["code_panel"]
            folder=work/"in"/str(len(jobs));out=folder/(name+".rs.z")
            out.parent.mkdir(exist_ok=True,parents=True)
            out.write_bytes(zlib.compress(json.dumps(dict(code_panel=panel,timeline_panel=svg)).encode(),1))
            shutil.copyfile(src.with_suffix(".rustc"),out.with_suffix(".rustc"))
            jobs.append((folder,out,variant,m.id,check,category,expected))
        dest=work/"view"
        subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",work/"in",dest],check=True)
        rb.args.view=dest
        for p in list(dest.iterdir()):p.rename(p.with_name("hit-"+p.name))
        counts=Counter()
        for folder,out,variant,mark,check,category,expected in jobs:
            d=rb.Drawing(folder,out)
            check(d)
            assert any(m.hit and m.id==mark for m in d.marks),(d.name,mark,variant)
            found=[x["style"]for x in d.issues if x["mark"]==mark and x["issue"]==category]
            assert found==expected,(d.name,mark,variant,expected,d.issues)
            counts[category,"control" if not found else "mutant"]+=1
            print(d.name,mark,variant,found,flush=True)
        print("Chromium",sum(counts.values()),dict(sorted(counts.items())))


if __name__=="__main__":
    main(base/sys.argv[1])
