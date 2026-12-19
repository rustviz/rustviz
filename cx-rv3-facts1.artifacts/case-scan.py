from read import *
import re,multiprocessing,concurrent.futures
sys.path.insert(0,"scripts")
import rv3_words as w
def tokens(data):
 if isinstance(data,dict):
    for k,v in data.items():
        if k in ('name','callee','receiver','qualified','producer','item','variant','field','base','expr','constructor','method','target','binding') and isinstance(v,str) and re.fullmatch(r"(?:[A-Z]\w*)(?:(?:::|\.)\w+)*",v):
            yield v
        if isinstance(v,(dict,list)):yield from tokens(v)
 elif isinstance(data,list):
    for part in data:yield from tokens(part)
def cand(f):
 l=[]
 for q in get(f)['audit']['records']:
    t=q['fact']
    for style in ("brief","explain"):
        a=q[style];s=a
        while m:=w.path.match(s):s=s[m.end():]
        if s==a or not s or not s[0].islower():continue
        for src in set(tokens(t)):
            target=src[0].lower()+src[1:]
            if s.startswith(target) and (len(s)==len(src) or not s[len(src)].isalnum()):
                l.append((f.name[:-2],q['body'],q['mark'],src,style,t["kind"],a))
 return l
with concurrent.futures.ProcessPoolExecutor(4,mp_context=multiprocessing.get_context("fork")) as pool:
 for lines in pool.map(cand,[f for tag in sys.argv[1:] for f in files(tag)],chunksize=6):
    for r in lines:print(*r,sep="\t")
