#!/usr/bin/env python3
"""probe.py REPO ENTRIES.tsv RENDER_ROOT > OUT.tsv: for each (snippet, line, var) row of ENTRIES (known-list TSV
columns), an independent rustc verdict and the drawn lanes. rustc: the snippet with `let _ = &mut VAR;` (then, in a
separate compile, `let _ = &VAR;`) inserted on a new line after LINE, compiled as an edition-2024 lib with the pinned
nightly; the error codes rustc reports on the inserted line (E0596 dropped: not-`mut` only). Drawn: every `line` /
`branch_line` element of VAR's column in RENDER_ROOT/<dir>/<name>.timeline.svg whose rows span LINE..LINE+1, as
(leg, state, tooltip text)."""
import html, json, os, re, subprocess, sys, tempfile
repo, entries, rroot = sys.argv[1:4]
chan = re.search(r'channel\s*=\s*"([^"]+)"', open(f'{repo}/rust-toolchain.toml').read()).group(1)
def rustc(src, at):
    with tempfile.TemporaryDirectory() as td:
        p = f'{td}/lib.rs'; open(p, 'w').write(src)
        r = subprocess.run(['rustup', 'run', chan, 'rustc', '--edition', '2024', '--crate-type', 'lib', '--emit=metadata',
                            '--error-format=json', '-o', f'{td}/out', p], capture_output=True, text=True)
    codes = []
    for l in r.stderr.splitlines():
        try: d = json.loads(l)
        except Exception: continue
        if d.get('level') != 'error' or not d.get('code'): continue
        if any(s['line_start'] == at and s['is_primary'] for s in d['spans']):
            codes.append(d['code']['code'] + ':' + d['message'])
    return [c for c in codes if not c.startswith('E0596')]
def strip(t): return re.sub(r'\s+', ' ', re.sub(r'<[^>]+>', '', html.unescape(t))).strip()
def drawn(snip, line, var):
    d, n = (snip.rsplit('/', 1) if '/' in snip else ('_', snip))
    if d == 'edition2024': d = 'edition2024'
    p = f'{rroot}/{d}/{n}.timeline.svg'
    if not os.path.exists(p): return ['NO RENDER']
    svg = open(p).read(); out = []
    for m in re.finditer(r'<(?:line|g)\b[^>]*>', svg):
        e = m.group(0)
        a = dict(re.findall(r'([\w-]+)="([^"]*)"', e))
        if (a.get("data-rv-label") or a.get("data-rv-var")) != var or a.get('data-rv-kind') not in ('line', 'branch_line'): continue
        if 'data-rv-line-end' not in a: continue
        if not (int(a['data-rv-line']) <= line and int(a['data-rv-line-end']) >= line + 1): continue
        s = f"leg={a.get('data-rv-leg','')} {a.get('data-rv-state')}: {strip(a.get('data-tooltip-text',''))[:220]}"
        if s not in out: out.append(s)
    return out or ['no lane over the gap']
for l in open(entries):
    f = l.rstrip('\n').split('\t')
    snip, line, var = f[0], int(f[2]), f[3]
    src = open(f'{repo}/rustviz-plugin/tests/{snip}.rs').read().split('\n')
    res = []
    for probe in (f'let _ = &mut {var};', f'let _ = &{var};'):
        s2 = src[:line] + [probe] + src[line:]
        res.append(probe.split('=')[1].strip() + ' -> ' + (', '.join(rustc('\n'.join(s2), line + 1)) or 'accepted'))
    print('\t'.join(f[:6] + [' || '.join(res), ' || '.join(drawn(snip, line, var))]), flush=True)
