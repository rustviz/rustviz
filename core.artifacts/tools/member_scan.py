"""Focus suite for #126. Include all field candidates and all omitted member drops."""
import os,sys,json,gzip
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from collections import Counter

def scan(job):
 k,f=job
 with gzip.open(f) as src:q=json.load(src)
 data=q['checks'];rows=[]
 cols={(m['body'],json.dumps(p,sort_keys=True)) for m in data['marks']['list'] if m['kind']=='Header' for p in m['on']['Column']['places']}
 for w in data['witnesses']:
  b=w['body']
  omitted={j['Member']:why for j,why in w['gap_table']['omitted'] if 'Member' in j}
  for i,c in enumerate(w['cleanup']):
   if not c['member']:continue
   p=c['intact']['place'] if 'intact' in c else c['place']
   displayed=(b,json.dumps(p,sort_keys=True)) in cols
   field=bool(p['projection']) and 'field' in p['projection'][-1] and all(step=='deref' or 'field' in step for step in p['projection'])
   rows.append([b,i,p,displayed,field,c['frequency'],omitted.get(i)])
 return k,rows

def main(p):
 book=json.load(open(p/'sources.json'))
 with ProcessPoolExecutor(max_workers=int(os.environ['STEVEDORE_THREADS'])) as pool:
  rows={k:d for k,d in pool.map(scan,((k,p/'pages'/(k+'.json.gz'))for k in sorted(book)),chunksize=12)if d}
 print(p.name,len(book),'pages',len(rows),'with split members',Counter(tuple(r[3:]) for items in rows.values() for r in items))
 (p/'members.json').write_text(json.dumps(rows,indent=1,ensure_ascii=False)+'\n')
if __name__=="__main__":
 for arg in sys.argv[1:]:main(Path(arg))
