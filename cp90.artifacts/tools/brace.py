# brace.py OUT: scope ends drawn on a row without `}` or a jump
import sys,re,glob,collections
for f in sorted(glob.glob(sys.argv[1]+'/*/*/*.lines')):
    p=f.split('/'); src=open('/'.join(p[:-1])+'/src/lib.rs').read().splitlines()
    col=None
    for l in open(f):
        m=re.match(r'(\S.*) \(\d+ edges',l)
        if m: col=m[1]; continue
        m=re.match(r'  dot L(\d+) lane \d+ \{(.*?)\}(.*)',l)
        if not m: continue
        r=int(m[1]); w=set(re.findall(r'"([\w-]+)"',m[2])); t=src[r-1] if r<=len(src) else ''
        t2=re.sub(r'//.*','',re.sub(r'"[^"]*"','""',t))
        if not(w&{'scope','drop','drop-if'}) or 'spur' in m[3] or '}' in t2 or re.search(r'\b(return|break|continue|panic|unreachable|todo|exit)\b|\?',t2): continue
        if 'temporary' in (col or ''): continue
        print(p[-3]+'/'+p[-2],col,'L%d'%r,sorted(w),m[3].strip(),'|',t.strip()[:80])
