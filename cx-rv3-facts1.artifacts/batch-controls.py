"""Run the two link workers' controls together against one product.
Use the exact worker files. Four CP56 controls also need the new CP57
caption keys. The untouched originals were run on the old product."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os,subprocess,sys

A=Path(__file__).parent.resolve()
R=Path(os.environ["RUNDIR"])
tag,prefix=sys.argv[1:3]
B=R/"big"
output=B/(prefix+"-controls")
output.mkdir(exist_ok=True)
assert output.parent==B
env=dict(os.environ,PYTHONDONTWRITEBYTECODE="1",TMPDIR=str(R/"tmp"),
         PYTHONPATH=os.pathsep.join(str(a) for a in (A,A/"links",A/"links-o",R/"prior")))
tasks=[f for group in ("links","links-o") for kind in ("controls","svg")
       for f in sorted((A/group).glob("*-"+kind+".py"))]
if len(sys.argv)>3:
    tasks=[f for f in tasks if f.stem in sys.argv[3:]]
assert tasks

def run(f):
    name=f.parent.name+"-"+f.stem
    cmd=[sys.executable,str(f),tag]
    if os.environ.get("GUARD_READINGS")=="1" and f.parent.name=="links-o" and f.stem=="guardarms-controls":
        cmd=[sys.executable,str(A/"after-guards.py"),tag]
    if f.stem in ("scopes-controls","scopes-svg","iterators-controls","iterators-svg"):
        cmd=[sys.executable,str(A/"after-questions.py"),tag,f.stem]
    if os.environ.get("PASS_READINGS")=="1":
        if f.stem=="jumps-controls":
            cmd=[sys.executable,str(A/"after-passes.py"),tag]
        if f.stem in ("siblings-controls","siblings-svg"):
            cmd=[sys.executable,str(A/"pass-siblings.py"),tag,f.stem]
    if os.environ.get("CONDITION_READINGS")=="1" and f.parent.name=="links":
        import runpy
        edits=runpy.run_path(str(A/"after-conditions.py"))["rows"]
        for row in edits:
            family,control,svg,*_=row.split()
            if (int(control) and f.stem==family+"-controls" or int(svg) and f.stem==family+"-svg"):
                cmd=[sys.executable,str(A/"after-conditions.py"),tag,f.stem]
                break
    if (os.environ.get("RECEIVER_READINGS")=="1"
            and (f.parent.name,f.stem) in {("links","index-receivers-svg"),("links-o","inputs-controls")}):
        cmd=[sys.executable,str(A/"after-receiver.py"),tag,f.stem]
    if (os.environ.get("INTERVAL_READINGS")=="1"
            and (f.parent.name,f.stem) in {("links","address-controls"),("links-o","counted-controls")}):
        cmd=[sys.executable,str(A/"after-intervals.py"),tag,f.stem]
    if (os.environ.get("RECEIPT_READINGS")=="1" and f.parent.name=="links-o"
            and f.stem in ("repointed-controls","repointed-svg")):
        cmd=[sys.executable,str(A/"after-receipts.py"),tag,f.stem]
    if (os.environ.get("RECEIPT_READINGS")=="1" and f.parent.name=="links"
            and f.stem in ("exits-controls","parameter-patterns-controls","issuance-controls")):
        cmd=[sys.executable,str(A/"after-bindings.py"),tag,f.stem]
    if (os.environ.get("RECEIPT_READINGS")=="1" and f.parent.name=="links"
            and f.stem=="option-references-svg"):
        cmd=[sys.executable,str(A/"after-option.py"),tag]
    if (os.environ.get("RECEIPT_READINGS")=="1" and f.parent.name=="links-o"
            and f.stem in ("bindings-controls","cycles-controls","fixedpaths-controls","inputs-controls")):
        cmd=[sys.executable,str(A/"after-bindings.py"),tag,f.stem]
    if (os.environ.get("RECEIPT_READINGS")=="1" and f.parent.name=="links-o"
            and f.stem in ("reused-controls","redeclarations-controls")):
        cmd=[sys.executable,str(A/"after-reused.py"),tag,f.stem]
    if (os.environ.get("RECEIPT_READINGS")=="1" and f.parent.name=="links-o" and f.stem=="reused-svg"):
        cmd=[sys.executable,str(A/"after-reused-svg.py"),tag]
    log=output/(name+".log")
    with log.open("w") as stream, (output/(name+".err")).open("w") as err:
        rc=subprocess.call(cmd,stdout=stream,stderr=err,env=env)
    print(name,rc,(log.read_text().splitlines() or [""])[-1][:204],flush=True)
    return rc

with ThreadPoolExecutor(int(os.environ.get("CHECKS",3))) as pool:
    checks=list(pool.map(run,tasks))
print("files",len(checks),"failed",sum(bool(x) for x in checks))
sys.exit(int(any(checks)))
