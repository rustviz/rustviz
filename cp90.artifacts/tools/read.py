#!/usr/bin/env python3
"""read.py today|trial PAGES_DIR PROGRAM.rs... : one version's texts, for reading.
Equal texts of one line stand together. What a rustc probe can settle or what says
nothing about the program's course (plain ownership of a line) is left out: BORING."""
import sys, re, os
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); sys.dont_write_bytecode = True
from view import marks, line
which = 2 if sys.argv[1] == "today" else 3
BORING = re.compile(r"$^") if __import__('os').environ.get('ALL_TEXTS') else re.compile(r"^(\S+( from L\d+)? (owns|holds) (an?|its) \S+( here)?\.( You can read and change it\.| \S+ isn’t mut, so you can’t change it\.| You can only read it, because .*| You can read and change it through \S+\.)?|\S+ gets its value as part of \S+\.|\S+ goes out of scope with \S+\.|\S+ goes out of scope\.|\S+ goes out of scope and its \S+ is dropped\.|\S+ goes out of scope\. Its resource is dropped\.|This only reads \S+\.|The caller passes an? .*|\S+ holds a .* here\.|\S+ holds an? \S+ reference( here)?\.|You can read, copy, borrow or change \S+ here\.|\S+ gets the \S+ that \S+ returns\.|\S+ receives the value returned by \S+\.|\S+! borrows \S+ immutably, only on this line\.|\S+ receives a value from the caller\.|Parameter \S+ goes out of scope when the function returns\.|\S+ now (owns|holds) an? \S+\.|This copies the value in \S+\.|\S+! borrows \S+ immutably for formatting\.|The immutable borrow of \S+ ends when the call in \S+! returns\.|This (line|path) (skips|tracks) .*|\S+ is copied (to|into) \S+\.|\S+ is an immutable reference\.|\S+ is a mutable reference\.|\S+ goes out of scope\. Its value moved out on L\d+, so nothing is dropped here\.|\S+ goes out of scope and \S+ is dropped with it\.|\S+ holds a value of (a Copy type|type \S+)( here)?\.|\S+ still holds a value\.)$")
for a in sys.argv[3:]:
    f = Path(a); p = Path(sys.argv[2]) / (f.stem + ".txt")
    if not p.exists(): continue
    src = f.read_text().split("\n"); ms = marks(p); print("=====", f.stem); told = set()
    for n in range(1, len(src) + 1):
        g = {}
        for m in ms:
            if line(m[0]) != n or ":fn" in m[0]: continue
            t = m[which].replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&")
            if not t or BORING.match(t): continue
            key = (m[0].split("@L")[0], t)
            if re.search(r":(line|branch_line|bracket)", m[0]):
                if key in told: continue
                told.add(key)
            i = m[0]; k = re.sub(r"@b\d+_p\d+", "", i.split("@L")[0]) if "@L" in i else i
            lm = re.search(r"@(L[\d-]+):(line|branch_line|bracket)", i)
            g.setdefault(t, []).append(k + ("|" + lm[1] if lm else "→" if ":arrow" in i else ""))
        if src[n-1].strip(): print(f"{n:3}|{src[n-1].replace('    ', '  ')}")
        for t, ks in g.items(): print("   ", ", ".join(dict.fromkeys(ks)), "::", t)
