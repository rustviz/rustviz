"""Edit rendered guards. Replay both styles in a new Chromium session
and require a reader finding after each structural or sentence change."""
from collections import Counter
import json,re,shutil,sys,subprocess,tempfile,zlib
from links.svg_replays import structural,words
from observe_case import base,rb,Path
from rv3_guard_positions import inspect

reference=base/sys.argv[1]
cases=[
    ("shadow_match_arm","opt@L9:dot:","for n","for other","Some part","None part"),
    ("box_payload_whole_move_898","b2@L19:dot:","for x","for other","*b2","b2"),
    ("combos/list_continue_after_reinit","cur@L11:dot:","for rest","for other","second field","third field"),
    ("combos/btree_prune_one_child_drop_flag","tree@L14:dot:","for left","for other","left in the","right in the"),
    ("match_guard_let_chain","s@b4_p1@L7:dot:",None,None,None,None),
    ("match_guard_let_chain","words@L7:dot:static_lend",None,None,None,None),
]

with tempfile.TemporaryDirectory(prefix="guard-",dir=base) as tmp:
    work=Path(tmp)
    jobs=[]
    for name,prefix,holder,wrong,lender,other in cases:
        path=reference/(name+".rs.z")
        d=rb.Drawing(reference,path)
        inspect(d)
        assert not d.issues
        issue="guard pattern and lane" if holder else "guard operand lane"
        assert d.stats[issue]
        key,=[m.id for m in d.marks if m.id.startswith(prefix) and m.hit and
              (holder is None or holder+" prevents reassignment" in m.words[0])]
        raw=json.loads(zlib.decompress(path.read_bytes()))
        edits=[("control",None)]
        for edit in (["column","source","row","hidden"] if holder else [])+["lane","no-lane"]:
            edits.append((edit,structural(edit)))
        if holder:
            for style in (0,1):
                edits.append(("holder "+str(style),words(style,holder,wrong)))
                edits.append(("source name "+str(style),words(style,lender,other)))
                edits.append(("permission "+str(style),words(style,"reassignment","assignment")))
        for change,edit in edits:
            svg=raw["timeline_panel"]
            if edit:
                svg,n=re.subn(r'<[^<>]*\bdata-rv-id="'+re.escape(key)+r'"[^<>]*>',lambda m:edit(m[0]),svg)
                assert n==1 and svg!=raw["timeline_panel"],(key,change)
            root=work/"cases"/str(len(jobs))
            file=root/(name+".rs.z")
            file.parent.mkdir(parents=True)
            file.write_bytes(zlib.compress(json.dumps(dict(code_panel=raw['code_panel'],timeline_panel=svg)).encode()))
            shutil.copyfile(path.with_suffix(".rustc"),file.with_suffix(".rustc"))
            jobs.append((root,file,change,issue))
    rb.args.view=work/"view"
    subprocess.run(["node","scripts/rv3_hovers.mjs","rustviz-lib/src/helpers.js",work/"cases",rb.args.view],check=True)
    for path in list(rb.args.view.iterdir()):
        path.rename(path.with_name("hit-"+path.name))
    results=Counter()
    for root,file,change,issue in jobs:
        d=rb.Drawing(root,file)
        inspect(d)
        if change=="control":
            assert not d.issues and d.stats[issue],file
        else:
            assert any(x["issue"]==issue for x in d.issues),(file,change,d.issues)
        results[change]+=1
        print(file.name,change,len(d.issues))
    print("Guard SVG trials",len(jobs),dict(results))
