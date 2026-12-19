"""Exercise the actual viewer, four separate marks on three source rows."""
from collections import Counter
import json,re,shutil,sys,tempfile,zlib,subprocess
from xml.sax.saxutils import escape
from links.svg_replays import read, structural, words
from observe_case import base,rb,Path,only
from rv3_receiver_order import inspect
from phase64cases import cases


def tagkey(m):
    return r'<[^<>]*\bdata-rv-id="(?:'+ '|'.join(map(re.escape,{m.id,escape(m.id)}))+r')"[^<>]*>'


def edit(svg, m, fn):
    new, n = re.subn(tagkey(m),lambda r:fn(r[0]),svg)
    assert n==1 and new!=svg,m.id
    return new


def before(svg, dot, glyph, mode):
    attr=('text','brief')[mode]
    attr='data-tooltip-'+attr
    def clause(m):
        tag = only(re.findall(tagkey(m),svg))
        text,=re.findall(attr+'="([^"]*)"',tag)
        return text.split('. ',1)[0].rstrip('.')+'.'
    x,y=clause(dot),clause(glyph)
    assert 'ends ' in y and 'ends ' not in x
    return edit(edit(svg,dot,words(mode,x,y)),glyph,words(mode,y,x))


def move(axis):
    return lambda text: re.sub(r'\b'+axis+r'="[^"]+"',axis+'="12"',text)


def replays(raw, start, mid, call, end):
    yield "control",raw
    for role,m in (("open",start),("input",mid),("icon",call),("close",end)):
        for change in ("hidden","row","lane","column","role","source"):
            yield role+" "+change,edit(raw,m,structural(change))
        for point in (("x","y") if role=="icon" else ("cx","cy")):
            yield role+" "+point,edit(raw,m,move(point))
        for s in (0,1):
            word="len" if role in ("input","icon") else ("borrow" if not s else "orrow")
            if role=="open" and "call needs" in m.words[s]:
                word="needs"
            yield role+" words "+str(s),edit(raw,m,words(s,word,"unrelated"))
    for styles in [(0,),(1,),(0,1)]:
        changed=raw
        for mode in styles:
            changed=before(changed,mid,call,mode)
        yield "reversal "+str(styles),changed


if __name__=="__main__":
    directory = base/sys.argv[1]
    with tempfile.TemporaryDirectory(prefix="middle-",dir=base) as tmp:
        work=Path(tmp)
        jobs=[]
        for name,owner,index in cases:
            b=read(directory,name,owner)
            claim=only(b.conclusions[k]for k in b.reasons[index]
                       if b.conclusions[k][-1]=="receiver activated after multiline input")
            assert claim,(name,index)
            start,mid,again,end=[b.d.marks[t]for t,*_ in claim[1]]
            assert mid==again
            call=only(t for t in b.d.marks if t.handle==mid.handle and t.line==mid.line and t.role=="call")
            assert call
            file=directory/(name+".rs.z")
            raw=json.loads(zlib.decompress(file.read_bytes()))
            for change,svg in replays(raw["timeline_panel"],start,mid,call,end):
                folder=work/"in"/str(len(jobs))
                out=folder/(name+".rs.z")
                out.parent.mkdir(parents=True)
                out.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw["code_panel"],timeline_panel=svg)).encode(),1))
                shutil.copyfile(file.with_suffix(".rustc"),out.with_suffix(".rustc"))
                jobs.append((folder,name,owner,index,change,mid.id))
        rb.args.view=work/"view"
        subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",work/"in",rb.args.view],check=True)
        for p in list(rb.args.view.iterdir()):
            p.rename(p.with_name("hit-"+p.name))
        counts=Counter()
        for folder,name,owner,index,change,mid in jobs:
            b=read(folder,name,owner)
            assert bool(b.reasons[index])==(change=="control"),(name,index,change,b.reasons[index])
            if change.startswith("reversal"):
                inspect(b.d)
                assert [i["mark"]for i in b.d.issues if i["issue"]=="multiline receiver input"]==[mid]
            counts[change]+=1
            print(name,owner,index,change,b.reasons[index])
        print("trials",len(jobs),dict(sorted(counts.items())))
