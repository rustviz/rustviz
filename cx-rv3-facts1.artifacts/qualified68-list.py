from read import *
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ["B"])
def need(job):
    root,f=job
    for q in get(f)["audit"]["records"]:
        cue=str(q.get("cue"))
        if "CallTest" in cue and "::" in cue:
            return str(f.relative_to(B/root))[:-2]
if __name__=="__main__":
    tag=sys.argv[1]
    jobs=[(t,p)for t in (tag,"examples-"+tag,"generated-"+tag)for p in files(t)]
    assert jobs
    with ProcessPoolExecutor(int(os.getenv("JOBS",3)))as pool:
        for name in pool.map(need,jobs,chunksize=6):
            if name:print(json.dumps(dict(file=name)))
