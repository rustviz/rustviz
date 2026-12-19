"""Reverse actual activation and release sequences without losing any words.
The SVG changes are confined to one style at a time, then to both.
"""
from collections import Counter
import json,re,shutil,sys,subprocess,tempfile,zlib
from observe_case import base,rb,Path
from rv3_receiver_order import inspect

# Each range contains whole contiguous sentences in a single physical element.
# Include releases carried by method icons. The last edit inserts the
# activation again after the release, keeping the first activation.
cases=[
    ("ref_move_copy_wording","r3@L11:dot:",[(2,3,4)]*2),
    ("self_assign_mut_ref_1556","p.r@L25:dot:",[(1,2,3)]*2),
    ("closure_call_mutref_var","ru@L9:dot:",[(3,4,5)]*2),
    ("nfix1_neon_p03_callee_name","e@b5_p0@L14:call:",[(0,1,2)]*2),
    ("generated/seed97001_000023","o2@L58:call:",[(0,1,2),(0,2,3)]),
    ("edition2024/progen_1906_1127_45_sibling_holder","o@L7:dot:",[(2,3,None),(2,4,None)]),
]

def transpose(tag, styles, spans):
    for mode in styles:
        attr=("text","brief")[mode]
        def change(m):
            seq=re.split(r"(?<=\.) ",m[2])
            i,j,k=spans[mode]
            if k is None:
                assert len(seq)==j+1 and "as_mut" in seq[i] and "ends" in seq[j]
                return m[1]+" ".join(seq+seq[i:j])+m[3]
            assert len(seq)>=k,(seq,i,j,k)
            swapped=seq[:i]+seq[j:k]+seq[i:j]+seq[k:]
            assert sorted(seq)==sorted(swapped) and seq!=swapped
            return m[1]+" ".join(swapped)+m[3]
        tag,n=re.subn(r'(\bdata-tooltip-'+attr+r'=")([^"]*)(")',change,tag)
        assert n==1
    return tag

with tempfile.TemporaryDirectory(prefix="direct-",dir=base) as tmp:
    work=Path(tmp)
    jobs=[]
    for name,prefix,ranges in cases:
        group="generated-" if name.startswith("generated/") else ""
        source=base/(group+sys.argv[1])
        file=source/(name+".rs.z")
        doc=json.loads(zlib.decompress(file.read_bytes()))
        key,=re.findall(r'data-rv-id="('+re.escape(prefix)+r'[^"]*)"',doc["timeline_panel"])
        for modes in [(),(0,),(1,),(0,1)]:
            svg=doc["timeline_panel"]
            svg,n=re.subn(r'<[^<>]*\bdata-rv-id="'+re.escape(key)+r'"[^<>]*>',
                          lambda m:transpose(m[0],modes,ranges),svg)
            assert n==1 and (svg==doc["timeline_panel"])==bool(not modes)
            folder=work/"inputs"/str(len(jobs))
            out=folder/(name+".rs.z")
            out.parent.mkdir(parents=True)
            out.write_bytes(zlib.compress(json.dumps(dict(code_panel=doc["code_panel"],timeline_panel=svg)).encode()))
            shutil.copyfile(file.with_suffix(".rustc"),out.with_suffix(".rustc"))
            jobs.append((folder,out,modes))
    rb.args.view=work/"view"
    subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",work/"inputs",rb.args.view],check=True)
    for path in list(rb.args.view.iterdir()):
        path.rename(path.with_name("hit-"+path.name))
    outcomes=Counter()
    for folder,path,modes in jobs:
        d=rb.Drawing(folder,path)
        inspect(d)
        found=[q for q in d.issues if q["issue"]=="receiver chronology"]
        if not modes:
            assert not d.issues and d.stats["receiver chronology"]>=2,path
        else:
            assert {i["why"][2] for i in found if i["reached"]}==set(modes),(path,modes,d.issues)
        outcomes[str(modes)]+=1
        print(path.name,modes,len(found))
    print("Rendered trials",len(jobs),dict(outcomes))
