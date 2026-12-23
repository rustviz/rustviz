"""bycause.py VERDICTS.tsv [N] : the contradicted sentences, each once per variable and row, by the reason's words; N examples each."""
import collections, csv, re, sys
L = [x for x in csv.DictReader(open(sys.argv[1]), delimiter="\t", quoting=3)]
bad = [x for x in L if x["verdict"] == "contradicted"]
c, ex, seen = collections.Counter(), collections.defaultdict(list), set()
for x in bad:
    k = (x["program"], x["mark"].split(":")[0].split(">")[0], x["sentence"])
    if k in seen: continue
    seen.add(k)
    r = re.sub(r"L\d+(-\d+)?|`[^`]*`", "·", x["reason"]); r = re.sub(r"(?<![a-z])\*?[a-z_]\w*(\.\w+)*(?= (goes|is|has|keeps|gets|doesn|moved|isn|from|still))", "·", r)[:62]
    c[x["kind"], r] += 1; ex[x["kind"], r].append(f'{x["program"].split("/")[-1]} {x["mark"].split(":")[0]} | {x["sentence"][:130]} | {x["reason"][:120]}')
und = sum(x["verdict"] == "undecided" for x in L)
print(len(seen), "places in", len({x["program"] for x in bad}), "programs;", len(L), "claims,", und, "undecided")
for k, n in c.most_common():
    print(f"{n:4} {k[0]} | {k[1]}")
    for e in ex[k][:int(sys.argv[2]) if len(sys.argv) > 2 else 3]: print("        ", e)
