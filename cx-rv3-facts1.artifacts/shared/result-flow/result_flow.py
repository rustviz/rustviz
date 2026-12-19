"""Normal nested-result lookup for the links reader, CP64 onwards.

The finder uses compiler and HIR data only. No usage of the text producer or
the CP65 triage labels for inferring identities. No coverage credit here.
"""
from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import argparse, json, os, sys
sys.path.insert(0,str(Path(__file__).resolve().parents[2]))
from observe_case import rb,base
from rv3_arguments import sole
from rv3_calls import call
from rv3_inventory import region_points
from rv3_link_issuance import reference
from rv3_link_phases import input_call
from rv3_observe import Body,pointer_targets
from rv3_results import parameter

def consumer(b, inner):
    """A single normal result used directly or adjusted for an argument."""
    i = inner.result
    e = b.events[i]
    if (not inner.written or b.blocks[e["at"][0]]["cleanup"]
            or e["successor"][1] != 0 or not b.blocks[e["successor"][0]]["real"]):
        return
    k = sole(b, i, {"Borrow", "Move"})
    if k is None:
        return
    source = b.events[k]
    stage = i
    if source["k"] == "Borrow":
        if (source["kind"] != "Shared" or source["place"] != dict(e["place"], projection=["deref"])
                or source["at"] != e["successor"]):
            return
        stage = reference(b, k)
        if stage is None:
            return
        k = sole(b, stage, {"Move"})
        if k is None:
            return
    moved = b.events[k]
    if moved["at"][0] != e["successor"][0] or not moved["move_out"]:
        return
    outer = input_call(b, stage, k)
    if not outer:
        return
    if stage != i and tuple(moved["at"]) not in region_points(b.raw["inferred"][str(source["region"])]):
        return
    return outer, moved["ordinal"], stage != i


def lookup(b):
    for i in b.kind['CallResult']:
        inner=call(b,i)
        if not inner or not inner.written:
            continue
        flow=consumer(b,inner)
        if not flow:continue
        outer,slot,adjusted=flow
        use=sole(b,i,{"Borrow","Move"})
        move=outer.args[slot]
        e=b.events[i]
        yield dict(program=b.d.name,body=b.body,index=i,at=e["at"],successor=e["successor"],
              returned=e["place"],inner=inner.block["callee"],inputs=inner.args,inner_hir=inner.written,
              adjustment=[use,reference(b,use)]if adjusted else [],move=move,passed=b.events[move]["place"],
              ordinal=slot,formal=parameter(outer,slot),outer=outer.block["callee"],outer_hir=outer.written,
              outer_argument=outer.argument(slot-1),outer_index=outer.result,consumer=b.events[move]["at"],
              inventory=b.rows[i]["rule"])

def file_job(job):
    tag,name,selection,viewer=job
    rb.viewer=rb.digest(Path(viewer).read_bytes())
    d=rb.Drawing(base/tag,base/tag/(name+".z"))
    targets=list(pointer_targets(d))
    rows=[]
    for raw in d.bodies.values():
        if selection and raw["body"] not in selection:continue
        b=Body(d,raw,targets)
        rows.extend(r for r in lookup(b)if not selection or tuple(r["at"]) in selection[b.body])
    return rows

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("tag",help="render folder name below RUNDIR/big, e.g. v64b")
    p.add_argument("--sites",type=Path,help="optional test selection only, as in sites.tsv")
    p.add_argument("--viewer",default="rustviz-lib/src/helpers.js",help="exact viewer that made the hits")
    args=p.parse_args()
    selected=defaultdict(dict)
    if args.sites:
        for line in args.sites.read_text().splitlines():
            name,body,k,j=line.split("\t")
            selected[name].setdefault(int(body),set()).add((int(k),int(j)))
    jobs=[]
    root=base/args.tag
    for f in sorted(root.rglob("*.rs.z")):
        name=str(f.relative_to(root))[:-2]
        if not args.sites or name in selected:
            jobs.append((args.tag,name,selected.get(name),args.viewer))
    assert jobs
    counts=Counter(files=len(jobs))
    with ProcessPoolExecutor(int(os.environ.get("JOBS",3)))as pool:
        for rows in pool.map(file_job,jobs,chunksize=4):
            for row in rows:
                print(json.dumps(row,ensure_ascii=False))
                counts["reborrow"if row["adjustment"]else"direct"]+=1
    print(dict(counts),file=sys.stderr)
