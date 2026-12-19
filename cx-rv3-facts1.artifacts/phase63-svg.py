"""Mutate the two physical halves of one joined tooltip independently."""
from collections import Counter
import json, re, shutil, subprocess, sys, tempfile, zlib
from xml.sax.saxutils import escape
from links.svg_replays import read, structural, words
from observe_case import base, rb, Path, only
from rv3_receiver_order import nested, inspect

examples = [
    ("crfix2_twophase_push_len",3,10,"push","len"),
    ("crfix2_twophase_index",3,11,"push","v[0]"),
    ("nfix1_neon_p11_shadow_mut",3,8,"push_str","len"),
    ("shapes/v13_s40_two_phase_hashmap",4,17,"insert","index"),
    ("known_bugs/1621_two_phase_reborrow",4,22,"add_len","len"),
]
reference = base/sys.argv[1]
def shift(axis):
    def edit(tag):
        return re.sub(r'\b'+axis+r'="\d+(?:\.\d+)?"', axis+'="12"', tag)
    return edit

with tempfile.TemporaryDirectory(prefix="phase63-",dir=base) as tmp:
    root = Path(tmp)
    jobs = []
    for name,owner,i,action,argument in examples:
        b = read(reference,name,owner)
        claim = only(b.conclusions[q] for q in b.reasons[i]
                     if b.conclusions[q][2]=="receiver reserved and activated around shared inputs")
        assert claim
        dot = b.by_target[claim[1][0][0]].m
        glyph = only(t.m for t in b.lines[dot.line] if t.m.role=="call" and t.m.handle==dot.handle)
        assert glyph and glyph.hit and dot.hit
        f = reference/(name+".rs.z")
        raw = json.loads(zlib.decompress(f.read_bytes()))
        edits = [(dot,"control",None)]
        for m,point,literal in ((dot,"cx",argument),(glyph,"x",action)):
            for what in ("hidden","row","lane","column","role","source"):
                edits.append((m,what,structural(what)))
            edits.append((m,"centre",shift(point)))
            for style in (0,1):
                edits.append((m,"operation "+str(style),words(style,literal,"different")))
                edits.append((m,"end "+str(style),words(style," ends"," starts")))
        for m,change,edit in edits:
            svg = raw["timeline_panel"]
            if edit:
                key = "(?:"+"|".join(map(re.escape,{m.id,escape(m.id)}))+")"
                svg,n = re.subn(r'<[^<>]*\bdata-rv-id="'+key+r'"[^<>]*>',lambda r:edit(r[0]),svg)
                assert n==1 and svg!=raw["timeline_panel"],(m.id,change)
            subdir = root/"in"/str(len(jobs))
            out = subdir/(name+".rs.z")
            out.parent.mkdir(parents=True)
            out.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw["code_panel"],timeline_panel=svg)).encode()))
            shutil.copyfile(f.with_suffix(".rustc"),out.with_suffix(".rustc"))
            jobs.append((subdir,name,owner,i,m.role,change))
    rb.args.view = root/"view"
    subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",root/"in",rb.args.view],check=True)
    for p in list(rb.args.view.iterdir()):
        p.rename(p.with_name("hit-"+p.name))
    outcomes=Counter()
    for folder,name,owner,i,role,change in jobs:
        b=read(folder,name,owner)
        assert bool(b.reasons[i])==(change=="control"),(name,role,change,b.reasons[i])
        outcomes[role+" "+change]+=1
    print(len(jobs),dict(outcomes))
