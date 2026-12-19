"""Compile the HIR for freestanding control suites into the readback cache."""
from observe_case import *
import subprocess
import rv3_attachments as primary
primary.args = rb.args
sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
work = rb.args.work
for folder in sys.argv[1:]:
    for source in sorted((Path(__file__).parent/folder).glob("*.rs")):
        hir = work/"hirlog"/"generated"/source.name
        hir.parent.mkdir(parents=True, exist_ok=True)
        digest = hashlib.sha256(source.read_bytes()+rb.driver).hexdigest()
        sha = hir.with_name(hir.name+".sha")
        if sha.is_file() and sha.read_text()!=digest:
            raise ValueError(("different test with same name", source))
        data = subprocess.check_output([work/"hir", "--sysroot", sysroot,
                                        *primary.compiler(source)[1:-1], source])
        hir.write_bytes(data)
        sha.write_text(digest)
        counts[folder] += 1
    assert counts[folder]
print(counts)
