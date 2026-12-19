"""Reject a false branch in either or both styles in the actual browser."""
import runpy,sys,json,zlib,shutil,tempfile,subprocess,re
from pathlib import Path
from observe_case import base,rb
from links.svg_replays import read,words

def first_clause(style,old,new):
    # Keep the first proof's byte range and all later boundaries valid.
    delta=len(new.encode())-len(old.encode())
    def update(tag):
        def shift(entry):
            pieces=entry.split(':')
            a,z=map(int,pieces[1+style].split('-'))
            assert a!=0 or z>=len(old.encode())
            pieces[1+style]=f'{a+delta if a else a}-{z+delta}'
            return ':'.join(pieces)
        tag=words(style,old,new)(tag)
        changed,n=re.subn(r'data-rv-proofs="([^"]+)"',lambda m:
            'data-rv-proofs="'+' '.join(map(shift,m[1].split()))+'"',tag)
        assert n==1
        return changed
    return update

def main(root):
    load=lambda k:runpy.run_path(str(Path(__file__).with_name(k)))
    alter=load("interval65-controls.py")["alter"]
    spec=load("replacements66-controls.py")
    name,sid,owner,ids=map(spec.get,("name","prefix","owner","keys"))
    b=read(root,name,owner)
    m=b.d.marks[44]
    f=root/(name+".rs.z")
    raw=json.loads(zlib.decompress(f.read_bytes()))
    jobs=[]
    with tempfile.TemporaryDirectory(prefix="guard-",dir=base)as tmp:
        work=Path(tmp)
        cases=[("control",())]+[(k,s) for k in spec["alternatives"]for s in [(0,),(1,),(0,1)]]
        for k,styles in cases:
            svg=raw["timeline_panel"]
            for style in styles:
                clause=spec["start"][style]
                svg=alter(svg,m,first_clause(style,sid+clause,k+clause))
            folder=work/"in"/str(len(jobs))
            out=folder/(name+".rs.z")
            out.parent.mkdir(exist_ok=True,parents=True)
            out.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw["code_panel"],timeline_panel=svg)).encode()))
            shutil.copyfile(f.with_suffix(".rustc"),out.with_suffix(".rustc"))
            jobs.append((folder,k,styles))
        dest=work/"view"
        subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",work/"in",dest],check=True)
        rb.args.view=dest
        for p in list(dest.iterdir()):p.rename(p.with_name("hit-"+p.name))
        for folder,k,styles in jobs:
            changed=read(folder,name,owner)
            mark=changed.d.marks[44]
            assert mark.hit==m.hit and mark.id==m.id
            for style in (0,1):
                assert mark.words[style]==(m.words[style].replace(sid+spec['start'][style],k+spec['start'][style])
                                      if style in styles else m.words[style])
            for i in ids:
                assert bool(changed.reasons[i])==(k=="control"),(i,k,styles)
            print(name,owner,m.id,m.hit,styles,k,ids,"stated" if k=="control"else"open")
        print("Chromium",len(jobs),"including one control",len(ids),"keys per trial")
if __name__=="__main__":main(base/sys.argv[1])
