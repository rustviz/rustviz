"""Filter accepted seeds; keep explicit feature counts."""
import sys,os,tempfile,collections,pathlib,concurrent.futures
sys.path.insert(0,'tools/progen')
sys.path.insert(0,os.getenv('GEN_SRC','tools/progen'))
import gen
from progen import compiles
def main():
    root=pathlib.Path(os.environ["GENERATED"])
    root.mkdir(parents=True,exist_ok=True)
    seed,count=map(int,sys.argv[1:3])
    filters={'recursive_enum','boxed_enum','user_enum','container_loan'}
    stats=collections.Counter()
    def produce(i):
        p=gen.generate(seed,i)
        if not os.getenv('ALL') and not filters.intersection(p.tags()):return ['other']
        name=f'seed{seed}_{i:06d}.rs'
        with tempfile.TemporaryDirectory() as d:
            yes,msg=compiles(p.render(),d)
            if not yes:return ['reject',msg]
        (root/name).write_text(p.render())
        return ['accept',*sorted(set(p.tags())&filters)]
    with concurrent.futures.ThreadPoolExecutor(int(os.getenv('JOBS','4'))) as pool:
        for result in pool.map(produce,range(count)):stats.update(result)
    print(seed,count,stats)
if __name__=="__main__":main()
