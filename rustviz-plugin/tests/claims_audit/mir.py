"""mir.py OUTPUT [fixture.rs ...]. With no fixtures, use OUTPUT/sample.json."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

out = Path(sys.argv[1])
names = sys.argv[2:] or sorted({row[0] for f in ["sample.json","prior.json"] for row in json.loads((out / f).read_text())})
for name in names:
    dest = out / "mir" / name[:-3]
    dest.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        subprocess.run(["rustc", "--crate-name=witness", "--crate-type=lib", "--edition=2024", "-Awarnings",
                        "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage", "--emit=metadata",
                        "--out-dir", scratch, "-Zdump-mir=nll", "-Zdump-mir-dir=" + scratch,
                        str(Path("rustviz-plugin/tests") / name)], check=True)
        files = list(Path(scratch).glob("*.nll.0.mir"))
        assert files, name
        for p in files:
            shutil.copy(p, dest)
        print(name, len(files))
