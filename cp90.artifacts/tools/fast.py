#!/usr/bin/env python3
"""fast.py BIN OUT=LIST... : draws the programs of each LIST (a file of paths, or a folder of .rs) into OUT/<name>.{json,txt}, as
render.py with RV3_ACCOUNT=1 does, but straight through the driver, without cargo: a third of the time. All lists share one
pool (JOBS, default 10); a program on several lists is compiled once. PAGES=DIR: all of them also as pages for the truth check
(text_truth.py --pages DIR), so that nothing is drawn twice. KEEP_ERR=1 keeps what it
writes to stderr (RV3_ACCOUNT_WHY=1) as OUT/<name>.err. Compiles only, runs nothing."""
import json, os, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
root = Path(__file__).resolve().parents[2]; bin_ = Path(sys.argv[1]).resolve()
T = next(p for p in sorted((Path(os.environ.get("RUSTUP_HOME", Path.home() / ".rustup")) / "toolchains").iterdir()) if p.name.startswith("nightly-2026-05-01"))
work = Path(tempfile.mkdtemp(prefix="fast-"))
pages = os.environ.get("PAGES") and Path(os.environ["PAGES"]).resolve(); home = root / "rustviz-plugin/tests"
if pages: pages.mkdir(parents=True, exist_ok=True)
def one(job):
    n, (src, outs) = job; out = outs[0]; d = work / f"{n}-{src.stem}" / "user-code"; (d / "src").mkdir(parents=True); (d / "src/lib.rs").write_bytes(src.read_bytes())
    env = dict(os.environ, CARGO_PRIMARY_PACKAGE="1", PLUGIN_ARGS=json.dumps({"write_to_cwd": False, "file": None}), RUSTC_PLUGIN_ALL_TARGETS="", CARGO_CRATE_NAME="user_code",
        CARGO_MANIFEST_DIR=str(d), CARGO_PKG_NAME="user-code", RUSTUP_TOOLCHAIN="nightly-2026-05-01", RV3_ACCOUNT="1", **({"RV_CLAIMS": "1"} if pages else {}), RV3_ACCOUNT_OUT=str(out / (src.stem + ".txt")),
        DYLD_FALLBACK_LIBRARY_PATH=f"{T}/lib:/usr/local/lib:/usr/lib", DYLD_LIBRARY_PATH=f"{T}/lib", LD_LIBRARY_PATH=f"{T}/lib", PATH=f"{bin_}:{T}/bin:" + os.environ["PATH"])
    r = subprocess.run([str(bin_ / "rv-plugin-driver"), f"{T}/bin/rustc", "--crate-name", "user_code", "--edition=2024", "src/lib.rs", "--crate-type", "lib",
        "--emit=metadata", "-o", str(d / "lib.rmeta"), "--sysroot", str(T), "--cap-lints", "allow"], cwd=d, env=env, capture_output=True, text=True)
    (out / (src.stem + ".json")).write_text(r.stdout)
    if r.returncode or not r.stdout.strip() or os.environ.get("KEEP_ERR"): (out / (src.stem + ".err")).write_text(r.stderr)
    for o in outs[1:]:
        for k in (".json", ".txt"): shutil.copy(out / (src.stem + k), o / (src.stem + k))
    if pages: (pages / ((src.relative_to(home).with_suffix("").as_posix() if src.is_relative_to(home) else src.stem).replace("/", "__") + ".json")).write_text(r.stdout)
    return f"{out.name}/{src.stem}" if r.returncode or not r.stdout.strip() else None
jobs = {}
for a in sys.argv[2:]:
    o, _, l = a.partition("="); o = Path(o).resolve(); o.mkdir(parents=True, exist_ok=True); l = root / l
    for f in sorted(l.glob("*.rs")) if l.is_dir() else l.read_text().split(): jobs.setdefault((root / f).resolve(), []).append(o)
with ThreadPoolExecutor(int(os.environ.get("JOBS", 10))) as pool: bad = [b for b in pool.map(one, enumerate(jobs.items())) if b]
print(f"{len(jobs)} programs, {len(bad)} failed", *bad)
