"""Find English article and verb collisions in actual joined tooltips for review."""
from read import *
import re
cases={
    'article':r'\b(?:the (?:original )?(?:the|a|an)|a (?:a|the|an)|an (?:the|a|an)) (?:copy|value|result|[A-Z]\w+ (?:part|payload)|reference|[A-Z]\w+\()',
    'joint':r'\bvariant, Only\b',
    'repeated':r'\b(owns|uses|move|moves|mutable|immutable|the|a|or|and|with|of|in|its|through) \1\b',
    'received':r'\b(?:provides|supplies) (?:the )?(?:the )?value (?:for|to) the value\b',
    'prep':r'\b(?:the original the|the current the|the same the|the the)\b',
    'agreement':r'\b(?:fields|holders|arms|references) (?:is|was|moves|gets|receives|uses)\b',
}
pats={k:re.compile(p) for k,p in cases.items()}
counts=collections.Counter(); stats=collections.Counter()
for mode in sys.argv[1:]:
    for f in files('hit-'+mode):
        stats['programs']+=1
        for index,m in get(f)['list']:
            stats['targets']+=1
            for style,s in enumerate(m['words']):
                stats['texts']+=1
                for k,p in pats.items():
                    if p.search(s):
                        counts[k]+=1
                        print(k,mode,f.name,m['id'],style,s,sep='\t')
print(stats,counts,file=sys.stderr)
