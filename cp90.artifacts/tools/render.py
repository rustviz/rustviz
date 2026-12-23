#!/usr/bin/env python3
"""render.py OUT FILE.rs... : draw each program (compile only) with the plugin in target/debug.
(RV_BIN: another folder with the two programs, so that a build can run meanwhile.)
Writes OUT/<name>.json (the plugin's answer), and with RV3_ACCOUNT=1 the trial's page OUT/<name>.txt."""
import os, subprocess, sys, tempfile, shutil
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
root = Path(__file__).resolve().parents[2]
bin_ = os.environ.get("RV_BIN", str(root / "target/debug"))
out = Path(sys.argv[1]).resolve(); out.mkdir(parents=True, exist_ok=True)
MAN = '[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n'
work = Path(tempfile.mkdtemp(prefix="render-"))
def one(f):
    f = Path(f).resolve(); name = f.stem
    d = work / name / "user-code"; (d / "src").mkdir(parents=True)
    (d / "Cargo.toml").write_text(MAN)
    shutil.copy(root / "rust-toolchain.toml", d / "rust-toolchain.toml")
    shutil.copy(f, d / "src/lib.rs")
    env = dict(os.environ, CARGO_TERM_COLOR="never", CARGO_INCREMENTAL="0")
    env["PATH"] = f"{bin_}:" + env["PATH"]
    lib = next(iter(sorted(Path("~/.rustup/toolchains").expanduser().glob("nightly-2026-05-01-*/lib"))), ""); env["DYLD_LIBRARY_PATH"] = env["LD_LIBRARY_PATH"] = str(lib)
    env["RV3_ACCOUNT_OUT"] = str(out / (name + ".txt"))
    r = subprocess.run([f"{bin_}/cargo-rv-plugin", "rv-plugin"], cwd=d, env=env, capture_output=True, text=True)
    (out / (name + ".json")).write_text(r.stdout)
    if r.returncode or not r.stdout.strip() or os.environ.get("KEEP_ERR"):
        (out / (name + ".err")).write_text(r.stderr)
    return name, r.returncode, bool(r.stdout.strip())
with ThreadPoolExecutor(int(os.environ.get("JOBS", 4))) as pool:
    res = list(pool.map(one, sys.argv[2:]))
bad = [n for n, c, ok in res if c or not ok]
print(f"{len(res)} programs, {len(bad)} failed", *bad)
