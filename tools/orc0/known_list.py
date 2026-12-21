#!/usr/bin/env python3
"""known_list.py REPO: KNOWN_ORACLE_FAILURES as TSV (snippet, check, line, var, issue, section), section = the
comment heading the entry sits under (the issue tag, or "kept" for "Programs kept from the closed 2.x fix PRs")."""
import re, sys
s = open(f'{sys.argv[1]}/rustviz-lib/tests/common/oracle.rs').read()
i = s.index('pub const KNOWN_ORACLE_FAILURES'); j = s.index('\n];', i)
sec = ''
for line in s[i:j].splitlines()[1:]:
    t = line.strip()
    if t.startswith('//'):
        m = re.match(r'// #(\d+)', t)
        sec = m.group(1) if m else ('kept' if 'Programs kept' in t else t)
        continue
    m = re.match(r'\("([^"]+)", "([\w-]+)", (\d+), "([^"]+)", (\d+)\)', t)
    if m: print('\t'.join(m.groups() + (sec,)))
