"""Run the ordinary readback test on an isolated copy with three changes.

From the workspace root, give a fresh working directory as the argument.
The original sources are only read. Keep the copy and all four logs.
"""

from pathlib import Path
import os
import shutil
import subprocess
import sys


def trial(name, expected=None):
    log = copy / f"{name}.log"
    test = "steps::parts::read_letters_back_from_both_panels"
    with log.open("w") as out:
        checked = subprocess.run(
            ["cargo", "test", "--offline", "--lib", test, "--", "--exact"],
            cwd=copy,
            env=dict(os.environ, CARGO_TARGET_DIR=str(copy / "target")),
            stdout=out, stderr=subprocess.STDOUT,
        )
    response = log.read_text()
    if expected is None:
        good = checked.returncode == 0 and f"test {test} ... ok" in response
    else:
        good = (checked.returncode == 101 and f"test {test} ... FAILED" in response
                and expected in response)
    if not good:
        raise SystemExit(f"Unexpected result in {log}")
    print(name, "caught" if expected else "passed", flush=True)


source = Path(__file__).resolve().parents[2]
copy = Path(sys.argv[1]).resolve()
copy.mkdir()
for name in ["src", "steps"]:
    shutil.copytree(source / name, copy / name)
for name in ["Cargo.toml", "rust-toolchain.toml"]:
    shutil.copyfile(source / name, copy / name)
shutil.copyfile(source.parent / "Cargo.lock", copy / "Cargo.lock")
trial("unchanged")

parts = copy / "src/steps/parts"
reader = parts / "mod.rs"
original = reader.read_text()
ready = "self.values = Some(result);"
assert original.count(ready) == 1
# Change the two accounts together before layout. The listing is
# unaltered and there is no surviving access to the forgotten name.
start = ready + """
        if self.written.statements.is_empty() {
            let proof = self.proof.as_mut().unwrap().as_mut().unwrap();
            let source = self.values.as_mut().unwrap().as_mut().unwrap();
"""
reader.write_text(original.replace(ready, start + """
            self.written.product.fields.pop();
            self.lowered.as_mut().unwrap().input.product.fields.pop();
            proof.drops[0].fields.pop();
            for h in [source, &mut proof.observed] {
                h.owners.pop();
                for gap in &mut h.gaps { gap.answers.pop(); }
                h.closes[0].drops.pop();
            }
        }
"""))
trial("forget_note", "wrong product, labels, operations or gaps")

reader.write_text(original.replace(ready, start + """
            proof.drops[0].fields.reverse();
            for h in [source, &mut proof.observed] {
                h.closes[0].drops.reverse();
            }
        }
"""))
trial("drop_note_first", "wrong physical expansion")

reader.write_text(original)
words = parts / "words.rs"
wording = words.read_text()
assert wording.count('"You can’t"') == 1
words.write_text(wording.replace('"You can’t"', '"You can"'))
trial("allow_forbidden_edits", "wrong words")
