#!/usr/bin/env python3
"""draw.py BINDIR OUT file.rs...|@SET : one compile per program, straight through the driver (no cargo).
OUT/ID/{page.json,events.jsonl,NAME.graph,...,stderr.txt}. No program is run. TRIAL=0: page without the trial."""
import json, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
HERE = Path(__file__).resolve().parent; TESTS = HERE.parents[1]/"rustviz-plugin/tests"
T = Path(os.environ.get("RUSTUP_HOME", Path.home()/".rustup"))/"toolchains"; T = next(p for p in sorted(T.iterdir()) if p.name.startswith("nightly-2026-05-01"))
bindir, out = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
trial = os.environ.get("TRIAL", "1") == "1"
only = os.environ.get("GRAPHS") == "1"   # only the trial's graphs: page and events of an earlier run stay
def ident(src): return src.stem if src.parent.name in ("book", "learner", "shapes", "tests", "programs", "src", "lanes", "unseen_c1", "unseen_c2", "unseen_c3", "unseen_c4") else f"{src.parent.name}__{src.stem}"
def one(src):
    src = Path(src).resolve(); d = out/ident(src); d.mkdir(parents=True, exist_ok=True)
    (d/"src").mkdir(exist_ok=True); (d/"src/lib.rs").write_bytes(src.read_bytes())
    env = dict(os.environ, RV_CLAIMS="1", RV3_TOOLTIP_V2="1", CARGO_PRIMARY_PACKAGE="1", PLUGIN_ARGS=json.dumps({"write_to_cwd":False,"file":None}), RUSTC_PLUGIN_ALL_TARGETS="",
        CARGO_CRATE_NAME="user_code", CARGO_MANIFEST_DIR=str(d), CARGO_PKG_NAME="user-code", RUSTUP_TOOLCHAIN="nightly-2026-05-01",
        DYLD_FALLBACK_LIBRARY_PATH=f"{T}/lib:/usr/local/lib:/usr/lib", LD_LIBRARY_PATH=f"{T}/lib", RV3_RUSTC_EVENTS=str(d/"events.jsonl"),
        PATH=f"{bindir}:{T}/bin:{Path.home()}/.cargo/bin:" + os.environ["PATH"])
    if trial: env.update(RV3_GRAPH_LINES="1", RV3_GRAPH_LINES_OUT=str(d))
    if only:
        env["RV3_GRAPH_LINES"] = "only"
        for k in ("RV3_TOOLTIP_V2", "RV3_RUSTC_EVENTS"): env.pop(k)
        for f in [*d.glob("*.graph"), *d.glob("*.lines"), *d.glob("*.svg")]: f.unlink()
    cmd = [str(bindir/"rv-plugin-driver"), f"{T}/bin/rustc", "--crate-name", "user_code", "--edition=2024", "src/lib.rs",
        "--crate-type", "lib", "--emit=metadata", "-o", str(d/"lib.rmeta"), "--sysroot", str(T), "--cap-lints", "allow"]
    try: r = subprocess.run(cmd, cwd=d, env=env, capture_output=True, text=True, timeout=120)
    except subprocess.TimeoutExpired: return ident(src), "TIMEOUT", 0
    if not only: (d/"page.json").write_text(r.stdout)
    (d/"stderr.txt").write_text(r.stderr)
    if "internal error" in r.stderr: return ident(src), "PANIC " + next(l for l in r.stderr.splitlines() if "internal error" in l)[:150], 0
    return ident(src), r.returncode, len(list(d.glob("*.graph")))
if __name__ == "__main__":
    t = time.time(); files = sys.argv[3:]
    if files and files[0].startswith("@"): files = (HERE/"sets"/(files[0][1:]+".txt")).read_text().split()
    files = [next((p for p in (Path(f), TESTS/f, HERE/'programs'/f) if p.exists()), f) for f in files]
    with ThreadPoolExecutor(int(os.environ.get("JOBS", "4"))) as ex: res = list(ex.map(one, files))
    bad = [r for r in res if r[1] != 0 or trial and not r[2]]
    print(f"{len(res)} programs, {len(bad)} not drawn, {time.time()-t:.0f}s"); [print(" ", *b) for b in bad[:20]]
