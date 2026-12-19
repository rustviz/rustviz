"""Targeted replay with the same compiler export and pointer observations."""
from observe_case import *
from rv3_closure_moves import inspect
from read import files, get
import json
import multiprocessing as mp


def check(arg):
    tag, path = arg
    stats = Counter(files=1)
    if not any("the captured " in w.lower() for _,row in get(path)["list"] for w in row["words"]):
        return stats, []
    name = path.relative_to(base/("hit-"+tag))
    d = rb.Drawing(base/tag,base/tag/name)
    inspect(d)
    stats['selected'] += 1
    stats.update(d.stats)
    return stats, d.issues


def main():
    names = [pre+sys.argv[1] for pre in ("","examples-","generated-")]
    jobs = [(tag,path) for tag in names for path in files("hit-"+tag)]
    counts = Counter()
    with mp.Pool(int(os.getenv("JOBS", 3))) as pool:
        for stats, out in pool.imap(check, jobs, chunksize=8):
            counts.update(stats)
            for issue in out:
                print(json.dumps(issue,ensure_ascii=False))
    print(counts, file=sys.stderr)
    if any(k.startswith("!") for k in counts):
        sys.exit(1)


if __name__=="__main__":main()
