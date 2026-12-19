"""Use the scrutinee, moved part and sibling inside each actual match arm."""
from pathlib import Path
import os,subprocess as sp,json
R=Path(os.environ["RUNDIR"])
dest=R/'big'/'variant-probes'
dest.mkdir(exist_ok=True)
def probe(stem,src,slot,binding,pattern,sibling):
    for name,use,expect in (
        ('whole',f"let _whole = &{binding};","E0382"),
        ('again',f"if let {pattern} = {binding} {{ let _ = probe; }}","E0382"),
        ('other',f"if let {sibling} = {binding} {{ let _ = probe; }}","E0382"),
        ('bound',"let _sibling = other;",None)):
        path=dest/(stem+'-'+name+'.rs')
        assert src.count(slot)==1
        arm,action=slot.split('=>')
        if name=='bound':
            arm=arm.replace(", .. }",", right: ref other, .. }" if stem=="left" else ", left: ref other, .. }").replace("item, _)","item, ref other)")
        modified=src.replace(slot,arm+'=> { '+use+action+' }')
        path.write_text(modified)
        proc=sp.run(['rustc','--edition=2024','-Awarnings','--crate-name=check','--crate-type=lib',
                     '--emit=metadata','--error-format=json',path,'-o',dest/'check.rmeta'],capture_output=True)
        path.with_suffix('.log').write_bytes(proc.stderr)
        issues=[q for l in proc.stderr.splitlines() if (q:=json.loads(l)).get('code')]
        errors=[q['code']['code'] for q in issues if q['level']=='error' and any(
                s["is_primary"] and use in modified.splitlines()[s["line_start"]-1] for s in q["spans"])]
        print(path.name,use,proc.returncode,errors)
        assert (proc.returncode==0 and not errors) if expect is None else proc.returncode and errors==[expect]
tree=(R/'dirs/task/ref/combos/programs/btree_prune_one_child_drop_flag.rs').read_text()
a,b="BTree::Split { left: ref probe, .. }","BTree::Split { right: ref probe, .. }"
probe("left",tree,"BTree::Split { left, .. } if go_left => left","tree",a,b)
probe("right",tree,"BTree::Split { right, .. } => right","tree",b,a)
message=(R/"big/generated/seed97001_000013.rs").read_text()
probe("pair",message,"Message::Pair(item, _) => drop(item)","packet","Message::Pair(ref probe, _)","Message::Pair(_, ref probe)")
