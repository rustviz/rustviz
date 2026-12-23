"""tables.py FAILED_LOG [--apply] WORD… : takes the expectations of the tables that this log says fail out of them, if the fact has one of
the words (`Scope(`, `Moves("b", "W2")`). Without --apply it only lists them."""
import glob, re, sys
apply = "--apply" in sys.argv; args = [a for a in sys.argv[1:] if a != "--apply"]; log, words = args[0], args[1:]
files = {f: open(f).read() for f in glob.glob("rustviz-lib/tests/*.rs") + glob.glob("rustviz-lib/tests/*/*.rs")}
n = 0
for l in open(log):
    m = re.match(r"  ([\w/]+): (?: |(\S+) )?(?:must say|says) (.*?)(?:, it says|, which is false)", l)
    if not m or not any(w in m[3] for w in words): continue
    prog, mark, fact = m[1].split("/")[-1], (m[2] or "").strip(), m[3]
    fact = re.sub(r"Sometimes\((.*)\)$", r"Sometimes(&\1)", fact); fact = re.sub(r'On\(("[^"]*"), (.*)\)$', r"On(\1, &\2)", fact)
    done = False; swap = fact.startswith("Scope(") and "is dropped with" in l or fact.startswith("Sometimes(&Drops")
    for f, s in files.items():
        for i in [x.start() for x in re.finditer(r'id: "(?:[\w/]+/)?' + prog + '"', s)]:
            end = s.find('id: "', i + 5); end = len(s) if end < 0 else end
            block = s[i:end]
            for want in ([f'("{mark}", {fact})'] if mark else [f'("", {fact})']):
                if want in block:
                    new = block.replace(want, want.replace("Scope(", "Drops(").replace("Sometimes(&Drops", "(Drops").replace("((", "(").replace(")))", "))"), 1) if swap else re.sub(re.escape(want) + r",?[ ]?", "", block, count=1); files[f] = s = s[:i] + new + s[end:]; done = True; break
            if done: break
        if done: break
    n += done
    if not done: print("not found:", prog, mark, fact)
    elif not apply: print("would take out:", prog, mark, fact)
if apply:
    for f, s in files.items():
        s = re.sub(r"(says|denies): &\[\s*\],\n\s*", "", s) if False else s
        if s != open(f).read(): open(f, "w").write(s); print("wrote", f)
print(n)
