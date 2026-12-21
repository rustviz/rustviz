#!/usr/bin/env python3
"""judge.py PROBE.tsv...: compare probe.py's rustc verdict with the drawn (non-gray) lane states per entry.
rustc state: free (both probes accepted), shared (only `&mut` conflicts), mut (`&` conflicts), partly / moved (E0382
partially / whole), unassigned (E0381). Drawn state per lane from its state attribute and text. Prints per entry
agree / differ / multi (several drawn states: the arm lanes), and a count."""
import collections, re, sys
def rs(probe):
    m, s = probe.split(' || ')
    if 'E0381' in probe: return 'unassigned'
    if 'E0382' in probe: return 'partly' if 'partially moved' in probe else 'moved'
    if re.search(r'E05\d\d|E0499', s): return 'mut'
    if re.search(r'E05\d\d|E0499', m): return 'shared'
    return 'free'
def ds(lane):
    st, t = re.match(r'leg=\S* (\S+): ?(.*)', lane).groups() if re.match(r'leg=\S* (\S+): ?(.*)', lane) else ('', lane)
    if st.endswith('_gray'): return None
    if 'partially moved' in t or 'Part of' in t and 'moved out' in t: return 'partly'
    if 'moved out' in t or 'has no value' in t or 'may have been moved' in t: return 'moved'
    if st.startswith('revoked') or "can't be used here: an exclusive borrow" in t: return 'mut'
    if st.startswith('partial_privilege'): return 'shared'
    if st.startswith('full_privilege') and st.endswith('_uninit'): return 'uninit'
    if st.startswith('full_privilege'): return 'free'
    return st or '?'
c = collections.Counter()
for p in sys.argv[1:]:
    for l in open(p):
        f = l.rstrip('\n').split('\t')
        r = rs(f[6]); d = sorted({x for x in map(ds, f[7].split(' || ')) if x})
        v = 'agree' if d == [r] else ('multi' if r in d else 'differ')
        c[(f[1], r, tuple(d), v)] += 1
        print(v, r, d, f[0], f[2], f[3], f[1], sep='\t')
for k, n in sorted(c.items(), key=lambda x: -x[1]): print('#', n, *k, file=sys.stderr)
