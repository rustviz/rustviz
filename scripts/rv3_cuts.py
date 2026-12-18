"""Run a standalone rustc frontend to get both sides of each MIR instruction.
The only data read from render directories is the list of source file names.
A separate loader cross-checks block sizes and loan numbers against raw MIR.
"""
import argparse
import bisect
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import hashlib
import os
from pathlib import Path
import subprocess as sp
import threading
import zlib

driver = Path(__file__).with_suffix(".rs")
rustc = sp.check_output(["rustc", "-vV"])
version = hashlib.sha256(rustc + driver.read_bytes() + driver.with_name("rv3_cut_hir.rs").read_bytes()).digest()


def cachepath(work, source):
    return work / "cuts" / hashlib.sha256(version + source).hexdigest()


class Body:
    def __init__(self, size, count):
        self.size = size
        self.count = count
        self.places = {}
        self.shape = {}
        self.loans = {}
        self.variants = {}
        self.dominator = {}
        self.lint_roots = {}
        self.legs = {}
        self.defs = defaultdict(list)
        self.fields = {}
        self.sets = defaultdict(list)
        self.offs = defaultdict(list)

    def at(self, pt, after=False):
        bb, n = pt
        idx = bisect.bisect_right(self.offs[bb], 2*n + after)
        if not idx:
            raise ValueError(("unknown state", pt))
        return self.sets[bb][idx-1]

    def check(self, raw):
        if self.size != len(raw["vars"]) or self.count != len(raw["blocks"]):
            raise ValueError(("different MIR", raw["name"], self.size, len(raw["vars"]), self.count, len(raw["blocks"])))
        for loan in raw["loans"]:
            site, _, _, _ = self.loans[loan["loan"]]
            if list(site) != loan["at"]:
                raise ValueError(("different loan", site, loan))
        for block in raw["blocks"]:
            if block["cleanup"] or not block["real"]:
                continue
            bb, n = block["end"]
            if not self.offs[bb] or self.offs[bb][0] != 0 or self.offs[bb][-1] > 2*n+1:
                raise ValueError(("different block", bb, n))


def load(work, source, mir):
    data = zlib.decompress(cachepath(work,source).read_bytes())
    out = {}
    branches, fields, definitions = [], [], []
    for rec in data.splitlines():
        tag, *xs = rec.split()
        if tag == b"b":
            num, size, count = map(int,xs)
            body = out[num] = Body(size, count)
        elif tag == b"p":
            k, key, shape = xs
            p = tuple(key.decode().split("."))
            body.places[p] = 1 << int(k)
            body.shape[p] = shape.decode()
        elif tag == b"l":
            i, x, y, kind, lender, carrier = xs
            body.loans[int(i)] = ((int(x),int(y)),kind.decode(),tuple(lender.decode().split(".")),
                                  tuple(carrier.decode().split(".")))
        elif tag == b"v":
            key, name, *members = (x.decode() for x in xs)
            body.variants[tuple(key.split("."))] = name, members
        elif tag == b"i":
            block, parent = map(int, xs)
            body.dominator[block] = parent
        elif tag == b"a":
            branches.append(xs)
        elif tag == b"d":
            definitions.append(xs)
        elif tag == b"f":
            fields.append(xs)
        elif tag == b"h":
            bb, n, owner, hid, start, stop = map(int, xs)
            body.lint_roots[bb, n] = owner, hid, start, stop
        elif tag == b"s":
            bb, offset = map(int,xs[:2])
            body.sets[bb].append(tuple(int(v,16) for v in xs[2:]))
            body.offs[bb].append(offset)
        else:
            raise ValueError(("bad state dump",rec))
    for xs in branches:
        owner,hid,index,*spans = map(int,xs[:-1])
        if owner in out:
            out[owner].legs[f"{hid}.{index}"] = (*spans,xs[-1].decode())
    for xs in definitions:
        owner,a,b,lo,hi,hid=map(int,xs[:6])
        if owner in out:
            out[owner].defs[xs[6].decode()].append((a,b,lo,hi,hid))
    for xs in fields:
        owner, start, end, _, _ = map(int, xs[:5])
        if owner in out:
            out[owner].fields[start,end,xs[6].decode()] = tuple(xs[5].decode().split(".")[1:]), xs[7].decode()
    for key,r in mir.items():
        out[key].check(r)
    return out


def run(src):
    f = cachepath(args.work,src.read_bytes())
    if f.exists():
        return True
    name = str(threading.get_ident())
    proc = sp.run([args.work/"cut_reader","--sysroot",sysroot,"--edition","2024",
                   "--crate-type","lib","--crate-name","user_code","-Awarnings",
                   "--emit=metadata","-o",args.work/(name+".rmeta"),src],capture_output=True)
    if proc.returncode:
        print(src, proc.stderr.decode(errors="replace")[:400], flush=True)
        return False
    tmp = f.with_suffix("."+name)
    tmp.write_bytes(zlib.compress(proc.stdout,2))
    tmp.replace(f)
    return True


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("root",nargs="+",type=Path)
    ap.add_argument("--work",required=True,type=Path)
    ap.add_argument("--tests",type=Path,default=Path("rustviz-plugin/tests"))
    ap.add_argument("--combos",type=Path,required=True)
    ap.add_argument("--examples",type=Path,required=True)
    ap.add_argument("--generated",type=Path,required=True)
    ap.add_argument("--jobs",type=int,default=5)
    args = ap.parse_args()
    (args.work/"cuts").mkdir(exist_ok=True,parents=True)
    sysroot = sp.check_output(["rustc","--print","sysroot"], text=True).strip()
    lib = sysroot+"/lib"
    sp.run(["rustc","--edition","2024",driver,"-L",lib,"-C","link-args=-Wl,-rpath,"+lib,
            "-o",args.work/"cut_reader"],check=True)
    files = []
    for root in args.root:
        for f in sorted(root.rglob("*.rs.z")):
            name = f.relative_to(root).with_suffix("")
            if name.parts[0]=="generated":
                src = args.generated/name.name
                if not src.is_file():
                    src = args.examples/name.name
            elif name.parts[0]=="combos":
                src = args.combos/name.name
            else:
                src = args.tests/name
            files.append(src)
    with ThreadPoolExecutor(args.jobs) as workers:
        success = sum(workers.map(run,files))
    print(success,"/",len(files),"compiled or current",version.hex())
    if success != len(files) or not success:
        raise SystemExit(1)
