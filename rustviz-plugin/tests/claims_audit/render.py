"""Run from the repo root. render.py INSTALL_ROOT OUTPUT_DIR off|contract [fixture ...]"""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import zlib

root, destination, mode, *selected = sys.argv[1:]
assert mode in ("off", "contract")
tests = Path("rustviz-plugin/tests")
files = [tests / name for name in selected] or sorted([*tests.glob("*.rs"), *tests.glob("*/*.rs")])
manifest = '[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n'
bin_dir = Path(root).resolve() / "bin"
assert (bin_dir / "rv-plugin-driver").is_file()


def render(path):
    target = Path(destination) / path.relative_to(tests)
    target.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory() as scratch:
        work = Path(scratch)
        (work / "bin").symlink_to(bin_dir)
        (work / "Cargo.toml").write_text(manifest)
        (work / "src").mkdir()
        (work / "src/lib.rs").write_bytes(path.read_bytes())
        env = dict(os.environ, CARGO_HOME=scratch, CARGO_TERM_COLOR="never")
        for key in ("RV3_CONTRACT", "RV3_FACTS", "RV3_ORACLE", "CARGO_TARGET_DIR"):
            env.pop(key, None)
        if mode == "contract":
            env["RV3_CONTRACT"] = "1"
        result = subprocess.run(["cargo", "rv-plugin"], cwd=work, env=env, capture_output=True)
        if result.returncode:
            data = json.dumps({"error": [result.returncode, result.stderr.decode().strip().splitlines()[-1]]}).encode()
            print(path, data, flush=True)
        else:
            data = result.stdout
            assert json.loads(data)["timeline_panel"]
        target.with_suffix(".z").write_bytes(zlib.compress(data, 1))
        return result.returncode == 0


with ThreadPoolExecutor(8) as pool:
    print(mode, sum(pool.map(render, files)), "successful of", len(files))
