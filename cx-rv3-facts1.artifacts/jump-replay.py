"""Only the independent scope/jump attachment check, including old trials."""
from observe_case import *
from rv3_jump_ends import inspect
from read import files
import json,multiprocessing as mp
def one(pair):
    tag,f=pair
    rb.args.examples=Path(os.environ["A"])/"review51" if tag.startswith("review51-") else base/'examples'
    d=rb.Drawing(base/tag,f)
    inspect(d)
    return tag,d.stats,d.issues
if __name__=='__main__':
    count=Counter()
    tags=sys.argv[1:]
    with mp.Pool(int(os.getenv("JOBS","3"))) as pool:
        for tag,stats,issues in pool.imap(one,((tag,f)for tag in tags for f in files(tag)),5):
            count.update({(tag,key):v for key,v in stats.items() if key.startswith(("!","figures","scope ends at","fallthrough"))})
            for q in issues:
                print(json.dumps(dict(build=tag,**q),ensure_ascii=False))
    print(count,file=sys.stderr)
