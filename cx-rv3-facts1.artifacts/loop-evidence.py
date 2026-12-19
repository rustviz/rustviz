"""Make the relevant passes observable on the five source fixtures."""
from pathlib import Path
from collections import Counter
import json, zlib, subprocess, os, sys

root = Path(os.environ["RUNDIR"])/"big"
out = root/"loops-rustc"
out.mkdir(exist_ok=True)
suite = [
    ("deferred_init_maybe_held_1036", "n1(2, true)", [(13,2), (16,1)]),
    ("borrow_ends_from_facts_review", "two_loops", [(22,1), (25,1)]),
    ("aggregate_iterator_controls_agg7", "main", [(19,2), (22,1), (25,1)]),
    ("for_head_moved_1129_1164", "nested", [(26,2), (27,2)]),
    ("approx_loop_one_pass_853", "main", [(12,2), (17,2)]),
]
for name, fun, visits in suite:
    path = Path("rustviz-plugin/tests")/(name+".rs")
    lines = path.read_text().splitlines(True)
    for line, _ in visits:
        assert lines[line-1].rstrip().endswith("{") and any(key in lines[line-1] for key in (" in ", "while let", "if x"))
        lines[line-1] += f'eprintln!("pass {line}");\n'
    stop = next(i for i in range(visits[-1][0],len(lines)) if lines[i].startswith('}'))
    lines[stop] = 'eprintln!("finished");\n}\n'
    if fun != "main":
        start = next(i for i,s in enumerate(lines) if s.startswith("fn "+fun.split("(")[0]+"("))
        call = fun if "(" in fun else fun+"()"
        lines = [*lines[start:stop+1], "fn main(){"+call+"}\n"]
    f = out/(name+".rs")
    f.write_text("".join(lines))
    exe = f.with_suffix("")
    subprocess.run(["rustc","--edition=2024","-Awarnings",str(f),"-o",str(exe)],check=True)
    run = subprocess.run([str(exe)],check=True,capture_output=True,text=True)
    print(name, "executed", run.stderr.splitlines())
    assert Counter(run.stderr.splitlines()) == Counter({**{"pass "+str(i):n for i,n in visits},"finished":1})
    for b in map(json.loads,zlib.decompress((root/sys.argv[1]/(name+".rs.rustc")).read_bytes()).splitlines()):
        for bb,data in enumerate(b["blocks"]):
            if not data.get("tested"):continue
            tests = [e for e in b["events"] if e.get("op")=="Discriminant" and e["place"]==data["tested"]]
            for e in tests:
                site = b["sites"]["bb%d[%d]" % tuple(e["at"])]
                if site["line"] not in dict(visits): continue
                cases = {v["name"]:dict(data["switch"]).get(v["tag"],data["otherwise"]) for v in e["variants"]}
                print(name, "L",site["line"],"body",b["body"],"switch",bb,"place",e["input"],cases)
