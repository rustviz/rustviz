"""Retest the two disputed transfers with one edited compiler dump at a time.

Supply the RV3_FACTS_SAVE directory and the executable built by Cargo
for rustviz-lib --test rv3_issues. None of the example programs are run.
"""
from pathlib import Path
from copy import deepcopy
import os, sys, json, subprocess, tempfile


def trial(binary, path, dump, wanted):
    with tempfile.TemporaryDirectory() as dest:
        (Path(dest)/path.name).write_text(json.dumps(dump))
        env=dict(os.environ, RV3_FACTS_DIR=dest, RV3_ISSUES_ONLY=path.name[:5], RV3_ISSUES_STRICT="1")
        run=subprocess.run([binary,"--exact","rv3_issue_cases_against_facts","--nocapture"],
                           env=env,text=True,cwd="rustviz-lib",
                           stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
        if wanted:
            assert run.returncode==0 and "1 of 1 issue tests pass" in run.stdout,run.stdout
        else:
            assert run.returncode!=0 and "FAIL "+path.name.split(".")[0] in run.stdout,run.stdout
        return [l.strip() for l in run.stdout.splitlines() if "in order:" in l or "expected one move" in l]


def controls(root, binary):
    for prefix, source, to in [("1704_","g","f"),("1705_","n","x")]:
        path,=root.glob(prefix+"*.facts.json")
        doc=json.load(open(path))
        assert not trial(binary,path,doc,True)
        count=0
        for bi,b in enumerate(doc["bodies"]):
            for i,(inp,rs) in enumerate(b["routes"]):
                use=b["steps"][inp["at"]]["uses"][inp["index"]]
                if use["op"] not in ("Move","Copy") or b["places"][use["slot"]]["label"]!=source:
                    continue
                if len(rs)!=1 or not isinstance(rs[0]["to"],dict) or "Place" not in rs[0]["to"]:
                    continue
                if b["places"][rs[0]["to"]["Place"]]["label"]!=to:
                    continue
                count+=1
                for test in ("wrong recipient","none","two"):
                    bas=deepcopy(doc)
                    route=bas["bodies"][bi]["routes"][i][1]
                    if test=="wrong recipient":
                        route[0]["to"]={"Place":use["slot"]}
                    elif test=="none":
                        route.clear()
                    else:
                        route.append({"to":{"Place":use["slot"]},"via":[inp]})
                    reasons=trial(binary,path,bas,False)
                    assert reasons,(test,prefix,inp)
                    print(prefix,source,to,inp,test,reasons[0])
        assert count==(1 if source=="g" else 2)


if __name__=="__main__":
    controls(Path(sys.argv[1]),Path(sys.argv[2]).resolve())
