"""Materialize a body-by-body check of the mark projection, without the web frontend."""
import argparse,collections,json,re,subprocess
from pathlib import Path

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("directory",type=Path)
parser.add_argument("--show",nargs="+")
parser.add_argument("--png",action="store_true")
args=parser.parse_args()
d=args.directory
out=d/'look'
out.mkdir(exist_ok=True)
lost=collections.Counter()
count=collections.Counter()
for p in sorted((d/'tables').rglob("*.rs.json")):
    src=p.name[:-8]
    if args.show and src not in args.show: continue
    for index,b in enumerate(json.loads(p.read_text())['bodies']):
        stem=out/f'{src}-{index}'
        for key in ['svg','graph','lines']:
            stem.with_suffix('.'+key).write_text(b[key])
        if args.png:
            subprocess.run(['rsvg-convert','-o',stem.with_suffix('.png'),stem.with_suffix('.svg')],check=True)
        table=[f'# {src}  {b["name"]}']
        for a,z,label,kind,text,why in sorted(b['marks'],key=lambda m:m[:4]):
            count[kind]+=1
            if kind=='line':
                sentences=why["sentences"] if "sentences" in why else [s for c in why["causes"] for s in c["text"]]
                if len(sentences)!=1: count["extra_state"]+=1
                if any(s.get("when") for s in sentences): count["condition"]+=1
            where=f'L{a}-{z}' if a!=z else f'L{a}'
            table.append(f'{where}\t{kind}\t{label}\t{text}')
        facts=lambda a: json.dumps(a,sort_keys=True)
        arrows=collections.Counter(facts(c['fact']) for a in b['arrows'] for c in a['mark']['causes'])
        if 'arrows' in b['ledger']:
            wanted=collections.Counter(facts(a['site']['fact']) for a in b['ledger']['arrows'])
            for difference,title in [(wanted-arrows,'NO ARROW'),(arrows-wanted,'NO TRANSFER')]:
                for k,n in difference.items():
                    lost[title]+=n
                    table.append(f'{title} x{n}\t{k}')
        else:
            for e in b['ledger']['entries']:
                if e['hidden'] or not e['link']: continue
                if not arrows[facts(e['fact'])]:
                    ln=e['link']
                    key=(str(ln['what']),list(ln['to'])[0] if isinstance(ln['to'],dict) else str(ln['to']))
                    lost[key]+=1
                    table.append('NO ARROW\t'+str(e['fact'])+' '+str(ln['from'])+' -> '+str(ln['to']))
        if args.show: print('\n'.join(table))
        stem.with_suffix('.tsv').write_text('\n'.join(table)+'\n')
print('Marks',count,'unpaired endpoints',lost)
if lost or count['extra_state'] or count['condition']:raise SystemExit(1)
